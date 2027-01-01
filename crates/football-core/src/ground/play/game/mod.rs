//! Continuous two-ended match. Tactical decisions at 20 Hz, physics at 120 Hz.
use super::*;
use sprint::RUSH;
use swerve::Swerve;
mod active;
mod aerial;
pub use aerial::contest::{AERIAL_AI, AERIAL_AI_ALL};
mod air_balance;
mod ankle;
mod articulation;
mod balance;
mod body;
mod box_play;
pub mod branch;
mod carry_inertia;
mod combos;
mod counter;
pub mod defence;
pub mod delivery;
mod dive;
pub mod env;
mod fitness;
mod full;
mod gait;
mod gesture;
mod goalkeeper;
mod heading;
mod high_ball;
mod laws;
mod limbs;
mod noise;
pub mod penalty;
mod pilot;
mod reaction;
mod referee;
mod rules;
mod setpiece;
mod skills;
mod sprint;
mod stage;
mod swerve;
mod touch;
mod traction;
use body::Cushion;
use combos::Wall;
use defence::Defence;
pub use delivery::CrossStyle;
use fitness::Fitness;
pub use heading::Aim;
use laws::Laws;
use noise::Noise;
pub use pilot::{Act, Command, Jump, Power};
use referee::Notes;
use skills::Feint;
pub use skills::Skill;
use stage::Halt;
use stage::Late;
use touch::{Contact, Keeper};
pub mod live;
mod tactics;
mod tempo;
use rules::Restart;
use setpiece::Routine;
use tactics::Plan;
pub use tactics::Style;

#[derive(Clone, Copy, Serialize, Debug)]
pub struct Options {
    /// Compatibility with the original, fixed-seed animation fixtures.
    pub legacy_physics: bool,
    /// Opt in to articulated body drives in both recorded and unrecorded games.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub active_body: bool,
    /// Dynamic segments, boot traction, advanced crosses and keeper reads.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub full_physics: bool,
    /// Adds dynamic support, duels, contested aerials and keeper reactions to full physics.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub realistic_physics: bool,
    /// Conservative outlet selection and pass timing on top of A99.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub calibrated: bool,
    /// Coupled boot, torso, aerial and keeper contacts with live rebound reads.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub contact_physics: bool,
    /// Match decisions, execution and positioning calibrated for contact physics.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub match_tuning: bool,
    /// Refine movement, ball control, shot and glove physics and charging decisions.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub realism_pass: bool,
    /// A155 transitions, officiating, touches and keeper positioning.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub composure: bool,
    /// Reads of contested crosses (A191), one bit per part so that each can be
    /// switched off alone. See `aerial::contest`. Implies composure.
    #[serde(skip_serializing_if = "zero_bits")]
    pub aerial_ai: u16,
    /// Another set for red, so that two settings can meet. Blue keeps the above.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aerial_ai_red: Option<u16>,
    /// Defenders sent to a cross tell earlier who will head it, and turn to
    /// the ball before they jump (A204). Needs `aerial_ai` with DEFEND.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub square_up: bool,
    /// Force 11-a-side open-play and header practice service profiles.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cross_style: Option<CrossStyle>,
    pub size: usize,
    pub seconds: u32,
    pub blue: Style,
    pub red: Style,
    pub red_starts: bool,
    pub shapes: [u16; 2],
    /// 0 is noise-free; any other value gives a repeatable variation.
    pub seed: u32,
    /// Settle a draw with penalties. Always done after 45 minutes or more.
    pub decide: bool,
    /// What a draw means. `Auto` goes by `decide` and the length.
    pub stage: Stage,
    /// Goals of both sides in the first leg.
    pub aggregate: [u32; 2],
    /// Shirts worn by a squad player from the start, one bit each.
    pub benched: u32,
}
/// What kind of match it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    #[default]
    Auto,
    /// A draw is a result.
    League,
    /// Extra time after a draw, then penalties.
    Cup,
}
impl Stage {
    pub fn parse(name: &str) -> Result<Self, String> {
        match name {
            "auto" => Ok(Self::Auto),
            "league" => Ok(Self::League),
            "cup" => Ok(Self::Cup),
            _ => Err("stage is auto, league or cup".into()),
        }
    }
}
fn zero_bits(bits: &u16) -> bool {
    *bits == 0
}
impl Options {
    fn physics_modes(mut self) -> Self {
        self.composure |= self.aerial_ai != 0 || self.aerial_ai_red.is_some_and(|x| x != 0);
        self.realism_pass |= self.composure;
        self.match_tuning |= self.realism_pass;
        self.contact_physics |= self.match_tuning;
        self.calibrated |= self.contact_physics;
        self.realistic_physics |= self.calibrated;
        self.full_physics |= self.realistic_physics;
        self.active_body |= self.full_physics;
        self
    }
}

impl Default for Options {
    fn default() -> Self {
        Self {
            legacy_physics: false,
            active_body: false,
            full_physics: false,
            realistic_physics: false,
            calibrated: false,
            contact_physics: false,
            match_tuning: false,
            realism_pass: false,
            composure: false,
            aerial_ai: 0,
            aerial_ai_red: None,
            square_up: false,
            cross_style: None,
            size: 7,
            seconds: 60,
            blue: Style::Wide,
            red: Style::Press,
            red_starts: false,
            shapes: [0; 2],
            seed: 0,
            decide: false,
            stage: Stage::Auto,
            aggregate: [0; 2],
            benched: 0,
        }
    }
}
#[derive(Clone, Copy, Serialize, Debug)]
struct Pitch {
    n: usize,
    x: f32,
    z: f32,
    half: u8,
    shapes: [u16; 2],
    /// Position every player fills, and who has been sent off.
    #[serde(skip)]
    posts: [u8; 22],
    #[serde(skip)]
    out: u32,
    /// Off for a short while.
    #[serde(skip)]
    away: u32,
}
impl Pitch {
    fn dir(self, team: usize) -> V {
        F * sign(team) * sign(self.half as usize)
    }
    /// Players of a team on the pitch, the keeper first.
    fn ids(self, team: usize) -> impl Iterator<Item = usize> + Clone {
        self.all(team).filter(move |&i| !self.gone(i))
    }
    fn clamp(self, p: V) -> V {
        V::new(
            p.x.clamp(0.5 - self.x, self.x - 0.5),
            0.,
            p.z.clamp(0.5 - self.z, self.z - 0.5),
        )
    }
    // Playing the ball may take a player over the line. Keeping the body half
    // a metre inside would leave a ball resting on the line out of reach.
    fn overrun(self, p: V) -> V {
        V::new(
            p.x.clamp(-self.x - 1., self.x + 1.),
            0.,
            p.z.clamp(-self.z - 1., self.z + 1.),
        )
    }
    fn area(self) -> f32 {
        if self.n == 7 { 12. } else { 16.5 }
    }
    fn box_width(self) -> f32 {
        if self.n == 7 { 13. } else { 20.16 }
    }
}
#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Entry {
    pub tick: u32,
    pub kind: &'static str,
    pub team: usize,
    pub player: Option<usize>,
    pub target: Option<usize>,
    pub ball: [f32; 3],
    /// What a goal was worth.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub points: Option<u32>,
}
/// Points for a headed goal. Every other goal, and a penalty in a shootout,
/// is worth one.
pub const HEADED: u32 = 2;
#[derive(Serialize, Default, PartialEq, Debug, Clone)]
pub struct ResultData {
    /// Points, not goals: a headed goal counts twice.
    pub score: [u32; 2],
    pub possession: [u32; 2],
    pub passes: [u32; 2],
    pub completed: [u32; 2],
    pub shots: [u32; 2],
    pub turnovers: u32,
    pub events: Vec<Entry>,
    pub fitness: Vec<Fitness>,
    pub contacts: Vec<Contact>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub aerials: Vec<aerial::Attempt>,
    /// Reads and outcome of every contested cross, with `aerial_ai` only.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<aerial::contest::Service>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub open_crosses: Vec<delivery::Delivery>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub box_runs: Vec<box_play::BoxRuns>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pursuits: Vec<box_play::Pursuit>,
    pub holds: Vec<u32>,
    pub saves: [u32; 2],
    pub mechanics: Mechanics,
    /// Seconds added to each half.
    pub added: [u32; 2],
    /// Penalties scored after a draw.
    pub shootout: [u32; 2],
    pub winner: Option<usize>,
    /// Seconds added to the halves of extra time.
    pub extra_added: [u32; 2],
    /// The side that had too few players left to go on.
    pub abandoned: Option<usize>,
}
/// What the pressing game produced, per team.
#[derive(Clone, Serialize, Default, PartialEq, Debug)]
pub struct Mechanics {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<active::Stats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full: Option<full::Stats>,
    /// Crossings below 70% stability, per side.
    pub stumbles: [u32; 2],
    /// Players whose upper body was displaced in an aerial challenge.
    pub aerial_impacts: [u32; 2],
    /// Substantial challenges on a ball carrier, including those ridden out.
    pub carrier_hits: [u32; 2],
    pub balance_losses: [u32; 2],
    pub contested_headers: [u32; 2],
    pub tired_kicks: [u32; 2],
    pub tired_touches: [u32; 2],
    pub through: [u32; 2],
    pub through_completed: [u32; 2],
    /// Passes released with an opponent within three metres.
    pub pressed: [u32; 2],
    pub pressed_completed: [u32; 2],
    /// Times a player had to drop out of the press to recover.
    pub winded: [u32; 2],
    /// Ticks spent driving forward with the ball into open space.
    pub driving: [u32; 2],
    /// Shots from outside eighteen metres.
    pub long_shots: [u32; 2],
    /// Passes to a teammate running past the wide carrier.
    pub overlaps: [u32; 2],
    /// Spells in which a carrier reached the byline.
    pub bylines: [u32; 2],
    pub cutbacks: [u32; 2],
    pub cutbacks_completed: [u32; 2],
    /// Teammates inside the box when a cross or cutback is struck in open play.
    pub box_arrivals: [u32; 2],
    /// Those teammates with an opponent close enough to challenge them.
    pub box_marked: [u32; 2],
    /// Overlap passes whose receiver was already being followed.
    pub overlaps_tracked: [u32; 2],
    /// A defender left the wide carrier to a teammate and took the overlap.
    pub handovers: [u32; 2],
    /// Wide carriers who turned inside a blocked full back.
    pub cuts: [u32; 2],
    /// Shots by a player who had just cut inside.
    pub cut_shots: [u32; 2],
    /// Return passes to a wide player who ran on after giving the ball.
    pub one_twos: [u32; 2],
    pub one_twos_completed: [u32; 2],
    /// Ball pushed into space by a carrier who then runs after it.
    pub knocks: [u32; 2],
    /// Of those, reached first by the same player.
    pub knocks_won: [u32; 2],
    /// Runs at pace with the ball that last a second or more.
    pub rushes: [u32; 2],
    /// Ticks spent on them.
    pub rushing: [u32; 2],
    /// Runs at pace broken off with a hard stop and the ball taken another way.
    pub turns: [u32; 2],
    /// Of those, ending with the ball kept and the defender left behind.
    pub turns_won: [u32; 2],
    /// Sprints chosen by players without the ball.
    pub sprints: [u32; 2],
    /// Balls taken down on the chest or thigh.
    pub body_traps: [u32; 2],
    /// Of those, brought under control by the same player.
    pub body_traps_kept: [u32; 2],
    /// Ticks spent shielding the ball from an opponent.
    pub shielding: [u32; 2],
    /// Feints and turns tried against a single defender.
    pub feints: [u32; 2],
    /// Of those, ending with the ball kept and the defender behind.
    pub feints_won: [u32; 2],
    /// Dropping balls near goal hit first time.
    pub volleys: [u32; 2],
    /// Headers aimed at goal from inside the box.
    pub headed_shots: [u32; 2],
    pub headed_goals: [u32; 2],
    /// Corners and free kicks swung into the box.
    pub deliveries: [u32; 2],
    /// Of those, first played by the attacking side.
    pub deliveries_won: [u32; 2],
    pub short_corners: [u32; 2],
    /// Free kicks shot straight at goal.
    pub direct_free_kicks: [u32; 2],
    /// Goals within ten seconds of a corner, free kick or penalty.
    pub set_piece_goals: [u32; 2],
    pub penalties_scored: [u32; 2],
    /// Fouls not whistled because the fouled side kept the ball.
    pub advantages: [u32; 2],
    pub fouls: [u32; 2],
    /// Of the fouls, balls played with the arm.
    pub handballs: [u32; 2],
    /// Boots too high next to an opponent.
    pub dangerous: [u32; 2],
    /// Restarts touched twice by the taker.
    pub double_touches: [u32; 2],
    /// Penalties taken again.
    pub retakes: [u32; 2],
    /// Corners given away by a keeper who kept the ball too long.
    pub held_too_long: [u32; 2],
    /// Slow restarts the referee counted down, and those lost that way.
    pub countdowns: [u32; 2],
    pub delays: [u32; 2],
    pub injuries: [u32; 2],
    pub drop_balls: [u32; 2],
    pub yellows: [u32; 2],
    pub reds: [u32; 2],
    pub subs: [u32; 2],
    /// Players replaced who took too long to leave.
    pub slow_subs: [u32; 2],
    /// Balls played back to the own keeper.
    pub back_passes: [u32; 2],
    /// Times the keeper left the goal to close down a carrier.
    pub charges: [u32; 2],
    /// Balls taken off an opponent's feet by the keeper.
    pub smothers: [u32; 2],
    /// Loose balls the keeper came out for.
    pub sweeps: [u32; 2],
    /// Of those, hit away first time.
    pub keeper_clears: [u32; 2],
    pub punches: [u32; 2],
    pub claim_jumps: [u32; 2],
    pub claim_catches: [u32; 2],
    pub claim_punches: [u32; 2],
    /// Shots lifted over a keeper off the line.
    pub chips: [u32; 2],
    /// Balls put down by the keeper to play on with the feet.
    pub put_downs: [u32; 2],
    /// Early forward balls right after a counter team wins possession.
    pub launches: [u32; 2],
    /// Shots within ten seconds of winning the ball in the own half.
    pub break_shots: [u32; 2],
}
#[derive(Serialize)]
pub struct Sample {
    tick: u32,
    ball: [f32; 3],
    owner: Option<usize>,
    players: Vec<Actor>,
    energy: Vec<f32>,
    balance: Vec<f32>,
    /// Strides completed since the last restart, per player.
    strides: Vec<f32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    reactions: Vec<reaction::Reaction>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    drives: Vec<active::SampleDrive>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    skeletons: Vec<full::SampleSkeleton>,
}
#[derive(Serialize)]
pub struct Game {
    options: Options,
    pitch: Pitch,
    pub outcome: ResultData,
    frames: Vec<Sample>,
}
#[derive(Clone)]
struct Match {
    legacy_physics: bool,
    field: Pitch,
    styles: [Style; 2],
    players: Vec<Runner>,
    roles: Vec<&'static str>,
    targets: Vec<V>,
    jump: Vec<Option<u32>>,
    // Allocated only while recording a replay.
    bodies: Vec<reaction::Body>,
    drives: Vec<active::Drive>,
    full_physics: bool,
    realistic_physics: bool,
    calibrated: bool,
    contact_physics: bool,
    match_tuning: bool,
    realism_pass: bool,
    composure: bool,
    // One set for each team.
    aerial_ai: [u16; 2],
    box_guard: [defence::Wall; 2],
    live_control: bool,
    live_cross: Option<(usize, V, f32)>,
    // A service ordered for the winger, A196. Nothing sets it in play.
    booked: Option<delivery::winger::Booked>,
    // What its runner was told to do with a cross, A197. Likewise.
    told: Option<delivery::receiver::Told>,
    cross_style: Option<CrossStyle>,
    skeletons: Vec<articulation::Skeleton>,
    limb_state: limbs::State,
    feet: Vec<traction::Feet>,
    header_read: Option<goalkeeper::HeaderRead>,
    dive: Option<dive::Dive>,
    approach: Option<aerial::Approach>,
    // Index of the cross being followed in the log.
    service: Option<usize>,
    recovery: Vec<u32>,
    winded: Vec<bool>,
    // Last pass: through the line, under pressure, cutback.
    delivery: (bool, bool, bool, bool),
    // Side of a cross or cutback still in flight.
    crossing: Option<f32>,
    box_play: Option<box_play::Phase>,
    at_byline: bool,
    // The present carrier has cut inside.
    has_cut: bool,
    /// Ticks the present run at pace with the ball has lasted.
    rush: u32,
    wall: Option<Wall>,
    // Running after their own push.
    chase: Option<usize>,
    // Tick and place where possession was last won in open play.
    won: Option<u32>,
    cushion: Option<Cushion>,
    // Direction in which the carrier shields the ball.
    guard: V,
    feint: Option<Feint>,
    swerve: Option<Swerve>,
    halt: Option<Halt>,
    routine: Option<Routine>,
    // Learned penalties of each team.
    books: [Option<penalty::Book>; 2],
    // Team and tick of the last set piece near goal, while it is still on.
    served: Option<(usize, u32)>,
    late: Option<Late>,
    notes: Notes,
    laws: Laws,
    aggregate: [u32; 2],
    // Long enough for substitutes, stoppage time and a decision.
    full: bool,
    length: u32,
    // Penalties after a draw, and who takes the next one.
    decider: bool,
    kicker: Option<usize>,
    // The keeper of this team was given the ball and may not handle it.
    fed: Option<usize>,
    // Ball as seen this tick, and its spin.
    sight: (V, V),
    spin: V,
    victim: Option<usize>,
    header_drill: bool,
    volley: Option<(usize, u32)>,
    // Earliest tick of each player's next feint.
    tricks: Vec<u32>,
    // The same for hard changes of direction.
    swerves: Vec<u32>,
    skills: Vec<Skill>,
    won_deep: bool,
    sprint: Vec<bool>,
    // Earliest tick of the next sprint.
    ready: Vec<u32>,
    trial: Option<(usize, u32)>,
    high_ball: Option<high_ball::Claim>,
    challenge: Option<box_play::Challenge>,
    keepers: [Keeper; 2],
    sway: Vec<air_balance::Sway>,
    held: bool,
    strike: Option<(usize, Plan, u32)>,
    noise: Noise,
    // Orders from outside. Nobody has any in a normal match.
    pilot: Vec<Option<Command>>,
    // Orders that only bend the built-in tactics.
    assist: Vec<Option<Command>>,
    // Header targets, locked shortly before the contact.
    aims: Vec<Option<Aim>>,
    // Chosen points for the built-in headers at goal.
    placed: Vec<Option<V>>,
    // A point and an effort that replace the whole built-in header plan.
    relayed: Vec<Option<(V, f32)>>,
    // Teammate, height and effort of a header that is to be laid off.
    intent: Vec<Option<heading::Relay>>,
    // What the built-in tactics want, whether or not anybody listens.
    advice: Vec<Command>,

    tick: u32,
    owner: Option<usize>,
    last: usize,
    control: Option<usize>,
    pending: Option<usize>,
    offside: u32,
    since: u32,
    dead: Option<Restart>,
    locked: u32,
    loose: bool,
    /// The team that headed the ball, until somebody plays it another way.
    headed: Option<usize>,
    data: ResultData,
}
/// Turn a facing direction towards another at a limited rate.
fn turn(face: V, to: V) -> V {
    let angle = face.cross(to).y.atan2(face.dot(to));
    Rotation::from_rotation_y(angle.clamp(-5. * DT, 5. * DT)) * face
}
impl Match {
    fn new(c: Options) -> Self {
        let c = c.physics_modes();
        let n = c.size;
        let (x, z) = if n == 7 { (21., 32.) } else { (34., 52.5) };
        let field = Pitch {
            n,
            x,
            z,
            half: 0,
            posts: std::array::from_fn(|i| (i % n) as u8),
            out: 0,
            away: 0,
            shapes: c.shapes.map(|shape| {
                if shape == 0 {
                    if n == 7 { 231 } else { 433 }
                } else {
                    shape
                }
            }),
        };
        Self {
            field,
            styles: [c.blue, c.red],
            legacy_physics: c.legacy_physics,
            players: vec![Runner::new(V::ZERO, F, 0); 2 * n],
            roles: vec!["shape"; 2 * n],
            targets: vec![V::ZERO; 2 * n],
            jump: vec![None; 2 * n],
            bodies: Vec::new(),
            full_physics: c.full_physics,
            realistic_physics: c.realistic_physics,
            calibrated: c.calibrated,
            contact_physics: c.contact_physics,
            match_tuning: c.match_tuning,
            realism_pass: c.realism_pass,
            composure: c.composure,
            aerial_ai: [c.aerial_ai, c.aerial_ai_red.unwrap_or(c.aerial_ai)],
            box_guard: [defence::Wall::usual(c.square_up); 2],
            live_control: false,
            live_cross: None,
            booked: None,
            told: None,
            cross_style: c.cross_style,
            header_read: None,
            skeletons: vec![Default::default(); if c.full_physics { 2 * n } else { 0 }],
            limb_state: Default::default(),
            feet: vec![Default::default(); if c.full_physics { 2 * n } else { 0 }],
            drives: if c.active_body || c.full_physics {
                vec![Default::default(); 2 * n]
            } else {
                Vec::new()
            },
            dive: None,
            approach: None,
            service: None,
            recovery: vec![0; 2 * n],
            winded: vec![false; 2 * n],
            delivery: (false, false, false, false),
            crossing: None,
            box_play: None,
            at_byline: false,
            has_cut: false,
            rush: 0,
            wall: None,
            chase: None,
            won: None,
            cushion: None,
            guard: V::ZERO,
            feint: None,
            swerve: None,
            halt: None,
            routine: None,
            books: [None, None],
            served: None,
            late: None,
            notes: Notes {
                fouls: vec![0; 2 * n],
                ..Notes::default()
            },
            laws: Laws::default(),
            aggregate: c.aggregate,
            full: n == 11 && c.seconds >= 2700,
            length: c.seconds * HZ,
            decider: false,
            kicker: None,
            fed: None,
            sight: (V::ZERO, V::ZERO),
            spin: V::ZERO,
            victim: None,
            header_drill: false,
            volley: None,
            tricks: vec![0; 2 * c.size],
            swerves: vec![0; 2 * c.size],
            skills: (0..2 * n)
                .map(|i| field.skill(i, if c.benched & (1 << i) != 0 { 9 } else { 0 }))
                .collect(),
            won_deep: false,
            sprint: vec![false; 2 * c.size],
            ready: vec![0; 2 * c.size],
            tick: 0,
            owner: None,
            last: 0,
            control: None,
            pending: None,
            offside: 0,
            since: 0,
            dead: None,
            locked: 0,
            loose: false,
            headed: None,
            data: ResultData {
                mechanics: Mechanics {
                    active: (c.active_body || c.full_physics).then(active::Stats::default),
                    full: c.full_physics.then(full::Stats::default),
                    ..Default::default()
                },
                fitness: vec![Fitness::default(); 2 * n],
                ..Default::default()
            },
            trial: None,
            high_ball: None,
            challenge: None,
            keepers: [Keeper::default(); 2],
            sway: vec![Default::default(); 2 * n],
            held: false,
            strike: None,
            noise: Noise::new(c.seed),
            pilot: vec![None; 2 * n],
            assist: vec![None; 2 * n],
            aims: vec![None; 2 * n],
            placed: vec![None; 2 * n],
            relayed: vec![None; 2 * n],
            intent: vec![None; 2 * n],
            advice: vec![Command::default(); 2 * n],
        }
    }
    fn log(
        &mut self,
        kind: &'static str,
        team: usize,
        player: Option<usize>,
        target: Option<usize>,
        p: V,
    ) {
        self.data.events.push(Entry {
            tick: self.tick,
            kind,
            team,
            player,
            target,
            ball: p.to_array(),
            points: None,
        });
    }
    fn restart(&mut self, s: Restart, ball: &mut RigidBody) {
        self.dive = None;
        self.approach = None;
        self.bodies.fill(Default::default());
        self.reset_drives();
        self.reset_full();
        let f = self.field;
        let spot = flat(s.spot);
        let dir = f.dir(s.team);
        let kickoff = matches!(s.kind, "kickoff" | "goal" | "halftime");
        self.show_cards(spot);
        self.change_players(s.kind);
        self.dawdle(s);
        let f = self.field;
        let mut routine = self.arrange(s);
        self.laws.early = None;
        if let Some(r) = &mut routine {
            self.jumps_the_gun(r);
        }
        self.routine = routine;
        self.laws.fresh = None;
        self.laws.call = None;
        let taker = if let Some(r) = &self.routine {
            r.taker
        } else if s.kind == "goal_kick"
            || s.kind == "drop" && f.z + spot.dot(dir) < f.area() && spot.x.abs() < f.box_width()
        {
            s.team * f.n
        } else {
            f.ids(s.team)
                .skip(1)
                .min_by(|&a, &b| {
                    f.anchor(a)
                        .distance(spot)
                        .total_cmp(&f.anchor(b).distance(spot))
                })
                .unwrap()
        };
        for i in (0..2 * f.n).filter(|&i| f.gone(i)) {
            self.players[i] = Runner::new(f.bench(i), f.dir(i / f.n), 0);
            self.roles[i] = "out";
            self.sprint[i] = false;
        }
        let mut occupied = Vec::<V>::with_capacity(2 * f.n);
        // Place the taker first. Projecting several defenders onto the same
        // exclusion circle can otherwise put them at exactly the same point.
        // Then everybody with a fixed job in the set piece.
        let jobs: Vec<_> = self
            .routine
            .iter()
            .flat_map(|r| r.jobs.iter().map(|j| (j.player, j.start)))
            .collect();
        let job = |i: usize| jobs.iter().find(|j| j.0 == i).map(|j| j.1);
        let order: Vec<_> = std::iter::once(taker)
            .chain(jobs.iter().map(|j| j.0))
            .chain((0..2 * f.n).filter(|&i| i != taker && job(i).is_none() && !f.gone(i)))
            .collect();
        for i in order {
            let t = i / f.n;
            let mut pos = if kickoff || i % f.n == 0 {
                f.anchor(i)
            } else {
                f.shape(i, spot, t == s.team, self.styles[t])
            };
            // Reorganise at a stoppage without erasing the previous run.
            // Only the two half starts use the exact formation template.
            if !matches!(s.kind, "kickoff" | "halftime" | "penalty") && i % f.n != 0 {
                let residual = self.players[i].pos - pos;
                pos += residual.clamp_length_max(6.) * if kickoff { 0.17 } else { 0.42 };
                pos = f.clamp(pos);
                if kickoff && pos.dot(f.dir(t)) > -0.5 {
                    pos -= f.dir(t) * (pos.dot(f.dir(t)) + 0.5);
                }
            }
            if let Some(start) = job(i) {
                pos = start;
            } else if s.kind == "penalty" {
                if i == (1 - s.team) * f.n {
                    pos = dir * (f.z - 0.16);
                } else if pos.dot(dir) > f.z - 18. {
                    pos -= dir * (pos.dot(dir) - f.z + 18.);
                }
            }
            if t != s.team && i % f.n != 0 {
                let delta = pos - spot;
                let distance = Self::apart(s.kind);
                if delta.length() < distance {
                    pos = f.clamp(spot + delta.normalize_or(-dir) * distance);
                }
            }
            if i == taker {
                pos = spot
                    - (if kickoff {
                        dir
                    } else {
                        (dir * f.z - spot).normalize_or(dir)
                    }) * 0.32;
            }
            if i == taker
                && let Some(back) = self
                    .routine
                    .as_ref()
                    .and_then(|r| r.approach(s.spot, penalty::RUN))
            {
                pos = back;
            }
            if i != taker {
                let min = if t == s.team || i % f.n == 0 {
                    0.65
                } else {
                    Self::apart(s.kind)
                };
                let legal = |q: V| {
                    q.distance(spot) >= min - 0.001
                        && (!kickoff || q.dot(f.dir(t)) <= 0.)
                        && (s.kind != "penalty" || i % f.n == 0 || q.dot(dir) <= f.z - 16.5)
                        && occupied
                            .iter()
                            .all(|other| q.distance(*other) > duel::WIDTH)
                };
                if !legal(pos)
                    && let Some(q) = (1..=32)
                        .flat_map(|ring| {
                            (0..24).map(move |k| {
                                let (x, z) = (k as f32 * std::f32::consts::TAU / 24.).sin_cos();
                                f.clamp(pos + V::new(x, 0., z) * (ring as f32 * 0.72))
                            })
                        })
                        .find(|&q| legal(q))
                {
                    pos = q;
                }
            }
            occupied.push(pos);
            self.players[i] = Runner::new(pos, f.dir(t), 0);
            self.jump[i] = None;
            self.sway[i] = Default::default();
            self.recovery[i] = 0;
            self.roles[i] = if i == taker { "restart" } else { "set" };
        }
        for fit in &mut self.data.fitness {
            fit.rest(s.kind == "halftime");
        }
        self.trial = None;
        self.strike = None;
        self.held = false;
        self.high_ball = None;
        self.challenge = None;
        self.keepers = [Keeper::default(); 2];
        self.last = taker;
        self.owner = None;
        self.control = None;
        self.pending = None;
        self.offside = 0;
        self.fed = None;
        self.loose = false;
        self.crossing = None;
        self.box_play = None;
        self.at_byline = false;
        self.has_cut = false;
        self.wall = None;
        self.chase = None;
        self.won = None;
        self.cushion = None;
        self.feint = None;
        self.swerve = None;
        self.halt = None;
        self.late = None;
        self.served = None;
        self.victim = None;
        self.volley = None;
        self.sprint.fill(false);
        self.dead = Some(s);
        self.since = self.tick;
        ball.set_translation(s.spot, true);
        ball.set_linvel(V::ZERO, true);
        ball.set_angvel(V::ZERO, true);
        ball.reset_forces(true);
        self.log(
            if s.kind == "goal" { "kickoff" } else { s.kind },
            s.team,
            Some(taker),
            None,
            s.spot,
        );
    }
    fn plan(&mut self, p: V, v: V) {
        let f = self.field;
        let drop = self
            .routine
            .as_ref()
            .filter(|r| r.kicked.is_some() && r.height > 0.)
            .and_then(|r| setpiece::drop_point(p, v, self.spin, r.height));
        let contenders = self.contenders(drop);
        let pursuits = self.pursue(p, v);
        for team in 0..2 {
            let dir = f.dir(team);
            let style = self.styles[team];
            let attack = self.owner.or(self.trial.map(|t| t.0)).unwrap_or(self.last) / f.n == team;
            let depth = p.dot(dir);
            let step_up =
                style == Style::Press && (!self.realism_pass || self.press_trigger(team, flat(p)));
            let press =
                step_up || depth < -0.18 * f.z || (style != Style::Counter && depth < 0.08 * f.z);
            let opposed = !attack && self.owner.is_some();
            // A settled carrier gets a runner on the line and, when closed
            // down, two teammates moving into open passing angles.
            let carrier = self
                .owner
                .filter(|&o| o / f.n == team && !self.held && o % f.n != 0);
            let line = f.line(team, p, &self.players);
            // Wide attack: one player goes past the carrier, three fill the box.
            let flank = carrier
                .and_then(|_| f.flank(team, flat(p)))
                .or(self.crossing.filter(|_| self.last / f.n == team));
            let overlap = carrier.zip(flank).and_then(|(o, s)| {
                f.ids(team)
                    .skip(1)
                    .filter(|&i| i != o && self.tick >= self.recovery[i])
                    .filter(|&i| f.anchor(i).x * s > f.x * 0.5)
                    .filter(|&i| self.wall.is_none_or(|w| w.giver != i))
                    .filter(|&i| self.players[i].pos.distance(flat(p)) < 28.)
                    .min_by(|&a, &b| {
                        let gap = |i: usize| self.players[i].pos.distance_squared(flat(p));
                        gap(a).total_cmp(&gap(b))
                    })
            });
            let mut area = [None; 3];
            if self.box_play.is_none()
                && let Some(s) = flank.filter(|_| depth > f.z - 32. || self.crossing.is_some())
            {
                for (k, (role, spot)) in f.zones(team, s).into_iter().enumerate() {
                    let pick = f
                        .ids(team)
                        .skip(1)
                        .filter(|&i| Some(i) != carrier && Some(i) != overlap)
                        .filter(|&i| self.wall.is_none_or(|w| w.giver != i))
                        .filter(|&i| self.tick >= self.recovery[i])
                        // Midfielders and forwards. The back line stays home.
                        .filter(|&i| f.anchor(i).dot(dir) > -f.z * 0.42)
                        .filter(|&i| area.iter().flatten().all(|&(j, _, _)| j != i))
                        .min_by(|&a, &b| {
                            let cost = |i: usize| {
                                self.players[i].pos.distance(spot)
                                    - if self.roles[i] == role { 4. } else { 0. }
                            };
                            cost(a).total_cmp(&cost(b))
                        });
                    area[k] = pick.map(|i| (i, role, spot));
                }
            }
            let giver = self.wall.map(|w| w.giver);
            let busy = |i: usize| {
                giver == Some(i)
                    || overlap == Some(i)
                    || area.iter().flatten().any(|&(j, _, _)| j == i)
            };
            let runner = carrier.filter(|_| area[0].is_none()).and_then(|o| {
                f.ids(team)
                    .skip(1)
                    .filter(|&i| i != o && !busy(i) && self.tick >= self.recovery[i])
                    .filter(|&i| self.players[i].pos.distance(flat(p)) < 32.)
                    .max_by(|&a, &b| {
                        let depth = |i: usize| self.players[i].pos.dot(dir).min(line);
                        depth(a).total_cmp(&depth(b)).then(b.cmp(&a))
                    })
            });
            let mut show = [None; 2];
            if let Some(o) = carrier
                && self.closest(o) < 3.5
            {
                let mut near: Vec<_> = f
                    .ids(team)
                    .skip(1)
                    .filter(|&i| i != o && Some(i) != runner && !busy(i))
                    .filter(|&i| self.tick >= self.recovery[i])
                    .collect();
                near.sort_by(|&a, &b| {
                    let gap = |i: usize| self.players[i].pos.distance_squared(flat(p));
                    gap(a).total_cmp(&gap(b))
                });
                for (k, &i) in near.iter().take(2).enumerate() {
                    let taken = show[0].map(|(_, spot)| spot);
                    show[k] = Some((i, f.show(i, p, taken, &self.players)));
                }
            }
            let mut hunt = [usize::MAX; 2];
            let mut best = [f32::MAX; 2];
            for i in f.ids(team).skip(1) {
                // Whoever took the restart has to leave it to somebody else.
                if self.laws.fresh.is_some_and(|x| x.1 == i) {
                    continue;
                }
                let r = self.players[i];
                let lead = (flat(p).distance(r.pos) / 10.).clamp(0.05, 0.85);
                let score = (flat(p + v * lead) - r.pos - r.vel * 0.18).length()
                    - if self.pending == Some(i) { 3. } else { 0. }
                    - if self.roles[i] == "race" { 0.6 } else { 0. }
                    // A fresher teammate takes over the press.
                    + if opposed && self.winded[i] { 6. } else { 0. };
                if score < best[0] {
                    best[1] = best[0];
                    hunt[1] = hunt[0];
                    best[0] = score;
                    hunt[0] = i;
                } else if score < best[1] {
                    best[1] = score;
                    hunt[1] = i;
                }
            }
            let mut defence = Defence::default();
            if !attack && !self.held {
                defence = self.defend(team, p);
                if let Some(h) = defence.ball.filter(|&h| h != hunt[0]) {
                    hunt = [h, hunt[0]];
                }
                if let Some((m, _)) = defence.cover {
                    self.data.mechanics.handovers[team] +=
                        u32::from(matches!(self.roles[m], "press" | "contain"));
                }
            }
            for i in f.ids(team) {
                let r = self.players[i];
                let keeper = i % f.n == 0;
                let dist = r.pos.distance(flat(p));
                let (role, target) = if self.tick < self.recovery[i] || self.grounded(i) {
                    ("recover", r.pos)
                } else if self.owner == Some(i) {
                    if self.held {
                        ("hold", r.pos)
                    } else if let Some(run) = self.swerve_run(i, p, v) {
                        run
                    } else {
                        let threat = f
                            .ids(1 - team)
                            .map(|j| r.pos - self.players[j].pos)
                            .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
                            .unwrap();
                        let escape = threat.normalize_or_zero() * (4. - threat.length()).max(0.);
                        let cut = i % f.n != 0
                            && f.inside(i, flat(p), style, self.roles[i] == "cut", &self.players);
                        if cut && !self.has_cut {
                            self.has_cut = true;
                            self.data.mechanics.cuts[team] += 1;
                        }
                        let drive = cut || self.space_ahead(i) && (!keeper || depth < -0.3 * f.z);
                        let guard = self
                            .shield(i, flat(p), threat)
                            .filter(|_| !drive && self.strike.is_none());
                        if let Some(way) = guard {
                            self.guard = way;
                        }
                        let trick = self.trick(i);
                        if let Some((_, way)) = trick {
                            self.guard = way;
                        }
                        let rush = if trick.is_some() || cut || guard.is_some() {
                            None
                        } else {
                            self.open_run(i, flat(p))
                        };
                        if let Some(way) = rush {
                            self.guard = way;
                        }
                        let role = if let Some((role, _)) = trick {
                            role
                        } else if rush.is_some() {
                            "rush"
                        } else if cut {
                            "cut"
                        } else if guard.is_some() {
                            "shield"
                        } else if drive {
                            "drive"
                        } else {
                            "carry"
                        };
                        (role, {
                            let ahead = f.heading(team, flat(p));
                            let wish = if let Some((role, way)) = trick {
                                // Slow down to sell it, then go.
                                if role == "feint" { way * 0.3 } else { way }
                            } else if let Some(way) = guard.or(rush) {
                                way
                            } else if cut {
                                f.diagonal(team, flat(p)) * 1.4 + escape * 0.3
                            } else if let Some(s) = f.flank(team, flat(p)) {
                                // Stay on the outside, a few metres from touch.
                                let drift = V::X * (s * (f.x - 4.) - p.x) * 0.05;
                                ahead * 1.4
                                    + escape * 0.4
                                    + if ahead == dir { drift } else { V::ZERO }
                            } else if ahead == dir {
                                dir * 1.4 + escape * 0.66 - V::X * p.x * 0.028
                            } else {
                                ahead * 1.4 + escape * 0.4
                            }
                            .normalize_or(dir);
                            // Keep a playable stride relative to the rolling ball.
                            let gap = flat(p - r.pos);
                            let chase = (gap - wish * 0.24) * 6.;
                            // Only accelerate behind the ball. Otherwise the
                            // runner overtakes it and settles out of reach.
                            let beat = trick.is_some_and(|t| t.0 == "beat");
                            let push = if rush.is_some() && gap.dot(wish) > 0.12 {
                                RUSH
                            } else if (drive || beat) && gap.dot(wish) > 0.12 {
                                4.2
                            } else {
                                1.65
                            };
                            r.pos + (wish * push + chase + flat(v) * 0.32) / 3.6
                        })
                    }
                } else if let Some(at) = self.mind_cross(i, p, v) {
                    ("keeper", at)
                } else if let Some(duty) = self.box_duty(i, pursuits[team]) {
                    duty
                } else if let Some(duty) = self.duty(i, drop, &contenders) {
                    duty
                } else if keeper
                    && self.owner.is_none()
                    && (self.pending == Some(i)
                        || self.fed == Some(team) && self.trial.is_some_and(|t| t.0 == i))
                {
                    // Come to meet a ball from a teammate, feet only.
                    let t = (dist / (6. + flat(v).length())).clamp(0.02, 0.78);
                    ("race", flat(p + v * t) - dir * 0.12)
                } else if let Some(out) = self.outing(i, p, v).filter(|_| keeper) {
                    out
                } else if keeper {
                    // Out of the goal a shot is met where the keeper stands.
                    let shot = v.dot(dir) < -9.;
                    let here = if shot { f.z + r.pos.dot(dir) } else { 0. };
                    let goal = -dir * (f.z - self.post(team, p).max(here.min(f.z)));
                    let t = if v.z.abs() > 0.01 {
                        ((goal.z - p.z) / v.z).clamp(0., 0.65)
                    } else {
                        0.
                    };
                    (
                        "keeper",
                        if let Some(at) = self.claim(i, p, v) {
                            at
                        } else if dist < 5. && self.owner.is_none() && v.length() < 9. {
                            flat(p)
                        } else {
                            goal + V::X
                                * ((p.x + v.x * t)
                                    * if t > 0. && v.dot(dir) < -6. { 1. } else { 0.54 })
                                .clamp(-3.45, 3.45)
                        },
                    )
                } else if self.trial.is_some_and(|(j, _)| j == i) {
                    ("trap", flat(p) + flat(v) * 0.22 - dir * 0.12)
                } else if self.owner.is_none()
                    && self.trial.is_none()
                    && (hunt[0] == i && pursuits[team].is_none() || self.pending == Some(i))
                {
                    let t = (dist / (6. + flat(v).length())).clamp(0.02, 0.78);
                    let target = if self.chase.is_some() {
                        // Both sides flat out after the push: match the ball's
                        // own speed plus whatever closes the gap.
                        r.pos + flat(v) / 3.6 + flat(p - r.pos)
                    } else {
                        flat(p + v * t) - dir * 0.12
                    };
                    ("race", target)
                } else if let Some(spot) = defence.block.filter(|_| defence.ball == Some(i)) {
                    ("press", spot)
                } else if let Some((_, spot)) = defence.cover.filter(|c| c.0 == i) {
                    ("cover", spot)
                } else if let Some(&(_, spot)) = defence.marks.iter().flatten().find(|m| m.0 == i) {
                    ("mark", spot)
                } else if !attack
                    && !self.held
                    && (press || dist < 5.)
                    && (hunt[0] == i || step_up && hunt[1] == i)
                    && self.winded[i]
                {
                    // Out of breath: stay goal-side and delay, don't dive in.
                    ("contain", flat(p) - dir * 4.)
                } else if !attack
                    && !self.held
                    && (press || dist < 5.)
                    && (hunt[0] == i || step_up && hunt[1] == i)
                {
                    if self.realism_pass
                        && let Some(at) = self.jockey(i, flat(p), hunt[1] == i)
                    {
                        ("contain", at)
                    } else {
                        (
                            "press",
                            flat(p + v * 0.16)
                                - dir
                                    * if style == Style::Press && depth < 0.
                                    // Step out to anyone within shooting range.
                                    || depth < -f.z * 0.45
                                    || v.length() > 4.8
                                    {
                                        0.
                                    } else {
                                        2.35
                                    },
                        )
                    }
                } else if let Some(spot) = self.wall_run(i, p) {
                    ("burst", spot)
                } else if let Some(&(_, role, spot)) =
                    area.iter().flatten().find(|(j, _, _)| *j == i)
                {
                    // Hold at the line until the ball is struck, then attack it.
                    let over = (spot.dot(dir) - line + 0.5).max(0.);
                    let wait = if self.crossing.is_some() { 0. } else { over };
                    (role, spot - dir * wait)
                } else if overlap == Some(i) {
                    let s = p.x.signum();
                    // Outside a carrier who is infield, inside one on the line.
                    let lane = if p.x.abs() < f.x - 7. {
                        f.x - 2.5
                    } else {
                        p.x.abs() - 7.
                    };
                    let ahead = (depth + 9.).min(line - 0.5).min(f.z - 4.);
                    ("overlap", V::X * s * lane + dir * ahead)
                } else if let Some(&(_, spot)) = show.iter().flatten().find(|(j, _)| *j == i) {
                    ("show", spot)
                } else if let Some((_, pass, _)) = self
                    .strike
                    .filter(|(_, pass, _)| pass.kind == "through" && pass.receiver == Some(i))
                {
                    // Go on the backswing. A late pass can leave them offside.
                    ("run", pass.target)
                } else if attack && self.breaking(team) && f.anchor(i).dot(dir) > -0.32 * f.z {
                    // Everyone from midfield up goes with the break.
                    let lane = r.pos.x * 0.7 + f.anchor(i).x * 0.3;
                    let ahead = (depth + 16.).min(line - 0.6);
                    ("break", V::X * lane + dir * ahead)
                } else if runner == Some(i) {
                    // Check back, then attack the line so that the pass finds
                    // a player already at speed and still onside.
                    let phase = (self.tick - self.since) % 336;
                    let depth = line
                        + match phase {
                            0..=150 => -6.,
                            151..=270 => -0.4,
                            // Impatient: a pass released now may be offside.
                            _ => 0.9,
                        };
                    let lane = r.pos.x + (f.anchor(i).x * 0.6 - r.pos.x) * 0.3;
                    ("run", V::X * lane + dir * depth)
                } else {
                    let shape = if style == Style::Press && !attack && !step_up {
                        Style::Balanced
                    } else {
                        style
                    };
                    let mut spot = f.shape(i, p, attack, shape);
                    if self.match_tuning && attack && matches!(style, Style::Press | Style::Counter)
                    {
                        spot = self.rest_defence(i, p, spot);
                    }
                    if attack && !self.held {
                        // Nobody waits behind the defence for a dead pass.
                        spot -= dir * (spot.dot(dir) - line + 0.6).max(0.);
                    }
                    let beaten = (r.pos - flat(p)).dot(dir) > 0.;
                    let role = if attack {
                        "support"
                    } else if style == Style::Counter && !self.held && beaten {
                        // The block only works with everyone behind the ball.
                        "drop"
                    } else {
                        "retreat"
                    };
                    (role, spot)
                };
                self.advice[i] = self.advise(i, role, target, p, v);
                let (role, target) = self.obey(i, role, p, v).unwrap_or((role, target));
                if role != self.roles[i] {
                    self.data.mechanics.charges[team] += u32::from(role == "charge");
                    self.data.mechanics.sweeps[team] += u32::from(role == "sweep");
                }
                self.roles[i] = role;
                let target = self
                    .fooled(i)
                    .or_else(|| self.wrong_footed(i))
                    .unwrap_or(target);
                self.targets[i] = if matches!(
                    role,
                    "carry"
                        | "drive"
                        | "cut"
                        | "shield"
                        | "feint"
                        | "beat"
                        | "race"
                        | "trap"
                        | "press"
                        | "charge"
                        | "sweep"
                        | "free"
                        | "guide"
                        | "surge"
                        | "rush"
                        | "check"
                        | "turn"
                ) {
                    f.overrun(target)
                } else {
                    f.clamp(target)
                };
            }
        }
    }
    /// Open grass ahead of a carrier: worth driving into at pace.
    fn space_ahead(&self, i: usize) -> bool {
        let f = self.field;
        let pos = self.players[i].pos;
        let dir = f.dir(i / f.n);
        // Out wide there is grass all the way to the byline.
        let limit = if f.flank(i / f.n, pos).is_some() {
            6.
        } else {
            12.
        };
        pos.dot(dir) < f.z - limit
            && f.ids(1 - i / f.n).all(|j| {
                let gap = self.players[j].pos - pos;
                let ahead = gap.dot(dir);
                gap.length() > 3.2
                    && (ahead < 0.
                        || ahead > 11.
                        || (gap - dir * ahead).length() > 1.6 + ahead * 0.35)
            })
    }
    /// Distance from a player to the nearest opponent.
    fn closest(&self, i: usize) -> f32 {
        let pos = self.players[i].pos;
        self.field
            .ids(1 - i / self.field.n)
            .map(|j| self.players[j].pos.distance(pos))
            .fold(10., f32::min)
    }
    fn movement(&mut self, p: V, v: V) -> Option<Restart> {
        if let Some(dive) = self.dive {
            dive.advance(self);
            return None;
        }
        let f = self.field;
        self.update_approach();
        self.refresh_contest(p, v);
        self.lock_aims();
        self.wind_up();
        self.read_high_ball(p, v);
        if self.tick.is_multiple_of(6) || self.tick == self.since + 1 {
            self.plan(p, v);
            self.choose_sprints(p);
        }
        // A carrier at full pace is met at pace.
        let rushed = self
            .owner
            .filter(|&o| matches!(self.roles[o], "rush" | "check" | "turn"))
            .map(|o| o / f.n);
        for i in (0..2 * f.n).filter(|&i| !f.gone(i)) {
            let chased = rushed.is_some_and(|t| t != i / f.n);
            let usual = match self.roles[i] {
                "contain" | "press" | "cover" | "drop" | "retreat" | "mark" if chased => 6.4,
                "carry" => 2.65,
                "shield" => 2.2,
                "feint" => 1.6,
                "beat" => 5.4,
                "drive" | "surge" => 4.9,
                "guide" | "free" => self.ordered_pace(i),
                "rush" => RUSH,
                "check" => 3.,
                "turn" => 6.2,
                "cut" => 4.5,
                // Take the ball in stride after a push.
                "trap" if self.chase == Some(i) => 5.,
                "trap" => 2.,
                "race" => 7.35,
                "press" => {
                    if self.styles[i / f.n] == Style::Press {
                        6.4
                    } else {
                        4.6
                    }
                }
                "keeper" => 5.8,
                "charge" | "sweep" => goalkeeper::OUT,
                "show" => 5.4,
                "run" | "overlap" | "burst" | "break" => 6.4,
                "near" | "far" | "spot" => 6.2,
                "contain" => 4.2,
                // Slower than the runners they follow: a good run still wins space.
                "cover" => 5.,
                "mark" => self.box_guard[i / f.n].pace(),
                "drop" => 5.2,
                _ => 3.45,
            };
            let max = self.careful(i, self.pace(i, usual) * self.skills[i].pace);
            let factor = self.data.fitness[i].capacity();
            let look = self.challenge_look(i).or_else(|| self.watches(i, p));
            if self.drives.get(i).is_some_and(active::Drive::down) {
                let r = &mut self.players[i];
                r.steer(V::ZERO, 13.);
                self.roles[i] = "recover";
                self.sprint[i] = false;
                self.data.fitness[i].step(r.vel.length(), 0., false);
                continue;
            }
            let able = self.can_jump(i, p);
            let order = self.jump_order(i);
            let contest_jump = self.challenge_jump(i, p, v);
            let claim = self.intercept_for(i);
            let approach = self.approach_for(i);
            let balance = self.players[i].balance;
            let stability = if self.legacy_physics {
                1.
            } else {
                1. - 0.36 * (0.85 - balance).max(0.)
            };
            let old = self.players[i].vel;
            let face = self.players[i].face;
            if let Some(a) = approach {
                a.steer(self, 7.35 * factor * self.skills[i].pace, factor);
            }
            let coasting = if i.is_multiple_of(f.n) {
                self.jump[i].is_some() && !self.legacy_physics
            } else {
                !self.drives.is_empty() && self.jump_height(i) > 0.
            };
            let waiting = self.full_physics && self.waiting_for_header(i);
            let r = &self.players[i];
            let delta = self.targets[i] + self.run_shift(i) - r.pos;
            let gain = if matches!(self.roles[i], "support" | "retreat") && !self.sprint[i] {
                0.8
            } else {
                3.6
            };
            if approach.is_none() {
                let mut target = delta * gain;
                if let Some(c) = claim {
                    let left = (c.meet.saturating_sub(self.tick) as f32 * DT).max(0.2);
                    target = (c.base - r.pos) / left;
                }
                if coasting {
                    target = r.vel;
                } else {
                    target = target.clamp_length_max(max * factor);
                }
                let acceleration = 10.5 * factor * stability;
                if self.match_tuning && !coasting && claim.is_none() {
                    target = self.contain_in_box(i, target, acceleration);
                }
                let (target, acceleration) = if self.full_physics && !coasting {
                    self.grip(i, target, acceleration)
                } else {
                    (target, acceleration)
                };
                let r = &mut self.players[i];
                r.steer(target, acceleration);

                if let Some(look) = look {
                    r.face = turn(face, look);
                }
            }
            let r = &mut self.players[i];
            // Near the goal keepers face the field, with or without the ball.
            if i.is_multiple_of(f.n) {
                let d = f.dir(i / f.n);
                let home = f.z + r.pos.dot(d) < 6.;
                let busy = matches!(
                    self.roles[i],
                    "charge" | "sweep" | "race" | "carry" | "drive"
                );
                if self.held && self.owner == Some(i) || home && !busy {
                    r.face = turn(face, d);
                } else if busy && r.vel.length() < 1. || !busy && delta.length() < 4. {
                    r.face = turn(face, flat(p - r.pos).normalize_or(d));
                }
            }
            let dt = 0.29;
            let reflex = !waiting
                && self.jump[i].is_none()
                && (matches!(self.roles[i], "race" | "free")
                    || self.routine.is_some() && !i.is_multiple_of(f.n))
                && (1.65..2.45).contains(&(p.y + v.y * dt - 4.905 * dt * dt))
                && flat(p + v * dt - r.pos - r.vel * dt).length() < 1.4;
            let takeoff = claim.is_some_and(|c| c.lift_off(self.tick)) && self.jump[i].is_none();
            if match order {
                Jump::Reflex => {
                    takeoff
                        || approach.map_or(contest_jump.unwrap_or(reflex), |a| a.jump(self.tick))
                }
                Jump::Stay => false,
                Jump::Now => able,
            } {
                self.jump[i] = Some(self.tick);
                if takeoff {
                    self.data.mechanics.claim_jumps[i / f.n] += 1;
                } else if contest_jump == Some(true)
                    && matches!(order, Jump::Reflex)
                    && approach.is_none()
                {
                    self.data.mechanics.full.as_mut().unwrap().challenge_leaps += 1;
                }
            }
            self.data.fitness[i].step(
                r.vel.length(),
                (r.vel - old).length() / DT,
                self.jump[i] == Some(self.tick) || approach.is_some_and(|a| a.launches(self.tick)),
            );
            let fit = &mut self.data.fitness[i];
            if self.roles[i] == "press" {
                fit.press();
            }
            if !self.winded[i] && fit.burst < 0.35 {
                self.winded[i] = true;
                self.data.mechanics.winded[i / f.n] += 1;
            } else if fit.burst > 0.7 {
                self.winded[i] = false;
            }
            self.regain(i, balance);
            if self.jump[i].is_some_and(|t| self.tick - t > 78) {
                self.jump[i] = None;
            }
        }
        let mut foul = None;
        let mut hit = None;
        let mut knock = None;
        let mut spill = None;
        for i in 0..2 * f.n {
            for j in i + 1..2 * f.n {
                let (l, r) = self.players.split_at_mut(j);
                let (a, b) = (&mut l[i], &mut r[0]);
                let gap = b.pos - a.pos;
                if gap.length_squared() > duel::WIDTH.powi(2) {
                    continue;
                }
                if gap.length_squared() < 1e-10 {
                    b.pos.x += 0.001;
                }
                if i / f.n != j / f.n && self.tick > self.since + 14 {
                    for (id, carrier, other) in [(i, *a, *b), (j, *b, *a)] {
                        // Hit while bringing the ball down, or just after
                        // playing it.
                        let taking = self.trial.is_some_and(|t| t.0 == id);
                        let gone =
                            self.owner.is_none() && self.last == id && self.tick < self.since + 48;
                        let charge = || {
                            let first = self.realism_pass
                                && self.data.contacts.last().is_some_and(|c| {
                                    c.player == i + j - id && self.tick.saturating_sub(c.tick) <= 24
                                });
                            rules::charge(
                                other,
                                carrier,
                                p,
                                self.realism_pass,
                                self.owner == Some(id),
                                first,
                            )
                        };
                        if (taking || gone) && self.late.is_none() && charge() {
                            hit = Some((i + j - id, id, other, carrier));
                            self.late = Some(Late {
                                call: f.foul(id / f.n, carrier.pos),
                                victim: id,
                                tick: self.tick,
                            });
                        }
                        if self.owner == Some(id) && charge() {
                            hit = Some((i + j - id, id, other, carrier));
                            foul = Some(f.foul(id / f.n, carrier.pos));
                            self.victim = Some(id);
                        }
                    }
                }
                if i / f.n != j / f.n {
                    let speed = rules::closing(*a, *b);
                    if knock.is_none_or(|k: (usize, usize, f32)| k.2 < speed) {
                        knock = Some((i, j, speed));
                    }
                }
                let incoming = (a.vel, b.vel);
                let height = [i, j].map(|k| {
                    active::lift(
                        self.drives.get(k),
                        self.data.fitness[k],
                        self.jump[k],
                        self.tick,
                    )
                });
                let airborne = !self.drives.is_empty() && height.iter().any(|&h| h > 0.);
                let collided = if (self.live_control || self.contact_physics)
                    && airborne
                    && i / f.n != j / f.n
                    && !i.is_multiple_of(f.n)
                    && !j.is_multiple_of(f.n)
                    && height.iter().all(|&h| h > 0.)
                    && let (Some(t1), Some(t2)) = (self.jump[i], self.jump[j])
                {
                    let hit = aerial::duel([(i, a), (j, b)], height, t1.abs_diff(t2));
                    if hit
                        && a.vel != incoming.0
                        && let Some(stats) = &mut self.data.mechanics.full
                    {
                        stats.air_duels += 1;
                    }
                    hit
                } else if airborne {
                    active::collide(i, j, a, b)
                } else if self.realistic_physics && !i.is_multiple_of(f.n) && !j.is_multiple_of(f.n)
                {
                    limbs::ground_duel([(i, a), (j, b)], self.owner, p)
                } else {
                    balance::collide(a, b, self.legacy_physics)
                };
                if collided {
                    let opponent = i / f.n != j / f.n;
                    let changes = [(i, a.vel - incoming.0), (j, b.vel - incoming.1)];
                    for (id, dv) in changes {
                        if !self.drives.is_empty() && !id.is_multiple_of(f.n) {
                            self.body_impact(id, i + j - id, dv);
                        }
                        if opponent && !self.bodies.is_empty() {
                            self.bodies[id].impact(id, i + j - id, dv);
                        }
                        if !self.legacy_physics && self.absorb(id, dv, p, opponent) {
                            spill = Some(id);
                        }
                    }
                }
            }
        }
        self.advance_sway();
        if let Some((by, victim, other, carrier)) = hit {
            self.offence(by, victim, other, carrier);
        } else if let Some((a, b, speed)) = knock
            && foul.is_none()
        {
            foul = self.clash(a, b, speed, p);
        }
        for r in &mut self.players {
            r.run_feet(p.y < 0.5 && flat(p).distance(r.pos) < 1.2);
        }
        if self.full_physics {
            self.plant();
        }
        self.advance_drives(p);
        self.sweep(p);
        self.reach(p, v);
        // A volley can be selected and hit in one tick, before the header
        // drill can end on first foot control.
        if !self.header_drill {
            self.try_volley(p, v);
        }
        self.swing(p, v);
        let call = foul.or_else(|| self.whistle());
        if call.is_none()
            && let Some(id) = spill
            && self.owner == Some(id)
        {
            self.spill(id, p);
        }
        call
    }
    fn pose(&self, i: usize) -> Rig {
        let mut rig = self.target_pose(i);
        if let Some(body) = self.skeletons.get(i)
            && body.ready()
        {
            body.apply(&mut rig);
        }
        rig
    }

    fn target_pose(&self, i: usize) -> Rig {
        let r = self.players[i];
        let mut rig = Rig::runner_pose(r, "player", self.roles[i], 0.015);
        rig.boot = TOE;
        gait::settle_hips(&mut rig, &r);
        if let Some(dive) = self.dive {
            dive.apply(self, i, &mut rig);
        }
        if i.is_multiple_of(self.field.n) {
            self.keepers[i / self.field.n].apply(&mut rig);
        }
        if let Some(a) = self.approach_for(i) {
            if !self.drives.is_empty() && a.attempt.choice == aerial::Choice::Stand {
                if self.tick + 38 >= a.attempt.meet {
                    rig.phase = "stand_header";
                }
            } else {
                a.pose(self.tick, r, self.field.dir(i / self.field.n), &mut rig);
            }
        }
        if let Some(start) = self.jump[i] {
            let t = (self.tick - start) as f32 * DT;
            let h = self.jump_height(i);
            for pt in &mut rig.points {
                *pt += UP * h;
            }
            if self.drives.is_empty() || i.is_multiple_of(self.field.n) {
                rig.points[0] += self.field.dir(i / self.field.n) * header::nod(t - 0.30, 0.85);
            }
            rig.phase = if t < 0.31 { "rise" } else { "descend" };
        }
        if self.full_physics {
            self.dive_neck(i, &mut rig);
        }
        if let Some(body) = self.drives.get(i) {
            body.apply(&mut rig);
        } else {
            self.sway[i].apply(&mut rig);
        }
        rig
    }
    fn capture(&self, poses: &mut [Rig]) {
        for (i, pose) in poses.iter_mut().enumerate() {
            *pose = self.pose(i);
        }
    }
    // `old` holds the poses from the end of the previous tick. Jump height and
    // nod depend on the clock, so recomputing them now would hide that motion.
    fn live(
        &mut self,
        world: &mut PhysicsWorld,
        id: RigidBodyHandle,
        old: &mut [Rig],
    ) -> Option<Restart> {
        let ball = &mut world.bodies[id];
        let p = ball.translation();
        self.sight = (p, ball.linvel());
        self.spin = ball.angvel();
        let foul = self.movement(p, ball.linvel());
        if foul.is_some() {
            return foul;
        }
        if self.full_physics {
            self.advance_skeletons();
            self.resolve_limbs();
        }
        self.play_ball(ball);
        if let Some(call) = self.laws.call.take() {
            return Some(call);
        }
        if self.tick.is_multiple_of(HZ) && !self.laws.absent.is_empty() {
            self.come_back(true);
        }
        if self.held {
            ball.set_gravity_scale(0., true);
            ball.reset_forces(true);
        } else {
            ball.set_gravity_scale(1., true);
            flight::prepare(ball);
        }
        world.step();
        let ball = &mut world.bodies[id];
        let next = self.contacts(ball, p, old).or_else(|| {
            self.field.boundary(
                p,
                ball.translation(),
                self.trial.map_or(self.last, |t| t.0) / self.field.n,
            )
        });
        let at = ball.translation();
        let next = next.map(|s| self.straight_in(s, at));
        self.separate_limbs(at);
        self.capture(old);
        let next = self.recall(next);
        self.review(next)
    }
    fn kick(&mut self, ball: &mut RigidBody, i: usize, plan: Plan) {
        self.kick_contact(ball, i, plan, None);
    }
    fn kick_contact(
        &mut self,
        ball: &mut RigidBody,
        i: usize,
        plan: Plan,
        hit: Option<ankle::Sweep>,
    ) {
        let p = ball.translation();
        let f = self.field;
        let team = i / f.n;
        let restart = self.dead.take().map(|s| s.kind);
        let plan = if self.calibrated && restart.is_none() && self.pilot[i].is_none() {
            self.release_target(i, flat(p), plan)
        } else {
            plan
        };
        let serve = self.serve(restart, team);
        self.restarted(restart, i);
        self.finish_hold();
        self.held = false;
        self.headed = None;
        self.trial = None;
        self.cushion = None;
        self.volley = None;
        self.strike = None;
        let delta = plan.target - flat(p);
        let distance = delta.length();
        let mut dir = delta.normalize_or(f.dir(team));
        let mut error = 0.;
        if plan.kind == "shot" && restart.is_none() {
            // A rushed shot across the body follows the approach angle.
            let r = self.players[i];
            let close = f
                .ids(1 - team)
                .map(|j| r.pos.distance(self.players[j].pos))
                .fold(3., f32::min);
            let pressure = (1. - close / 3.).max(0.);
            let lean = side(dir).dot(r.face);
            let plant = side(dir).dot(p - r.pos);
            error = 0.22 * lean
                + 0.28 * plant
                + (0.09 * pressure + 0.09 * (1. - r.balance)) * sign(r.active);
            dir = (dir + side(dir) * error).normalize();
        }
        let (speed, lift, spin) = match plan.kind {
            "shot" => (
                28. - error.abs() * 6.,
                (distance * 0.2).min(4.5) + error.abs() * 7.,
                -3.,
            ),
            "cross" => ((distance * 0.84 + 2.).clamp(12., 24.), 6.4, 9.),
            "long" => ((distance * 0.62 + 4.).clamp(14., 27.), 7.2, 5.),
            "knock" => {
                // Rolled off the instep. A sliding ball would lose a third of
                // its speed to the grass at once.
                let speed = distance * 0.25 + 5.2;
                (speed, 0.3, speed / R * 0.8)
            }
            "through" | "one_two" => ((distance * 0.45 + 6.).clamp(8., 17.), 0.65, 0.),
            "cutback" => ((distance * 0.5 + 7.).clamp(9., 16.), 0.5, 0.),
            "throw_in" => ((distance * 0.65).clamp(6., 14.), 4., 0.),
            _ => ((distance * 0.55 + 6.).clamp(7., 18.), 0.65, 0.),
        };
        let chip = (plan.kind == "shot" && restart.is_none())
            .then(|| self.chip(i, flat(p), dir))
            .flatten();
        let (speed, lift, spin) = chip.map_or((speed, lift, spin), |(s, l)| (s, l, 6.));
        self.data.mechanics.chips[team] += u32::from(chip.is_some());
        let power = 0.78 + 0.22 * self.data.fitness[i].capacity();
        let speed = if chip.is_some() { speed } else { speed * power };
        let speed =
            if self.live_control && restart.is_none() && chip.is_none() && plan.kind == "shot" {
                speed
                    * match self.pilot[i].map(|c| c.power) {
                        Some(Power::Soft) => 0.68,
                        Some(Power::Firm) => 0.91,
                        Some(Power::Hard) => 1.10,
                        _ => 1.,
                    }
            } else {
                speed
            };
        let receiver = plan.receiver.filter(|_| {
            f.n == 11 && plan.kind == "cross" && restart.is_none() && self.routine.is_none()
        });
        let service = receiver
            .filter(|_| {
                self.live_control
                    || self.pilot[i].is_none()
                    || (self.full_physics && self.cross_style.is_some())
            })
            .map(|j| self.delivery_plan(p, i, j));
        let (dir, speed, lift) = service.map_or((dir, speed, lift), |cross| {
            let v = cross.velocity;
            // A far-post delivery can fall short as the winger tires.
            (
                flat(v).normalize_or(dir),
                flat(v).length().min(28. * power),
                v.y,
            )
        });
        let (dir, speed, lift) = serve.map_or((dir, speed, lift), |(v, _)| {
            (flat(v).normalize_or(dir), flat(v).length(), v.y)
        });
        let (mut dir, mut speed) = self.noise.kick(dir, speed);
        let mut lift = lift;
        if self.tune_tempo()
            && restart.is_none()
            && self.pilot[i].is_none()
            && plan.kind == "shot"
            && chip.is_none()
        {
            let foot = hit.map_or(self.players[i].active, |s| s.foot);
            (dir, speed, lift) = self.shot_execution(i, p, dir, speed, lift, foot);
        }
        if self.routine.as_ref().is_some_and(|r| r.kind == "direct") && serve.is_some() {
            // Whipped over a wall into a corner: harder than a simple pass.
            for _ in 0..3 {
                (dir, speed) = self.noise.kick(dir, speed);
            }
            lift += self.noise.lift();
        }
        if let Some(shot) = self
            .routine
            .as_ref()
            .and_then(|r| r.shot)
            .filter(|_| serve.is_some())
        {
            (dir, lift) = self.noise.aim(dir, lift, shot.risk());
        }
        if restart.is_none() && !self.legacy_physics {
            let quality = self.technique(i);
            if quality < 1. {
                self.data.mechanics.tired_kicks[team] +=
                    u32::from(self.data.fitness[i].fatigue() > 0.);
                let plant = (flat(p) - self.players[i].pos).dot(side(dir));
                let skew = plant.clamp(-0.42, 0.42) * 0.43 * (1. - quality);
                dir = (dir + side(dir) * skew).normalize_or(dir);
                speed *= 1. - 0.36 * (1. - quality);
                lift *= 1. - 0.25 * (1. - quality);
            }
        }
        if plan.kind == "throw_in" {
            ball.set_translation(flat(p) + UP * 1.94, true);
        }
        let spin = service
            .and_then(|cross| cross.spin)
            .unwrap_or(side(dir) * spin);
        if self.contact_physics
            && restart.is_none()
            && matches!(
                plan.kind,
                "pass" | "long" | "through" | "one_two" | "cutback" | "shot" | "cross"
            )
            && let Some(hit) = hit
        {
            let request = dir * speed + UP * lift;
            let (impulse, rotation) = if self.match_tuning
                && self.pilot[i].is_none()
                && service.is_some()
                && self.live_cross.is_none_or(|(id, _, _)| id != i)
            {
                self.strike_service(i, hit, ball, request, spin, 28. * power)
            } else if self.realism_pass
                && self.tune_tempo()
                && self.pilot[i].is_none()
                && plan.kind == "pass"
                && !i.is_multiple_of(f.n)
            {
                self.strike_service(i, hit, ball, request, spin, 18. * power)
            } else {
                self.strike_ankle(i, hit, ball, request, spin)
            };
            ball.apply_impulse(impulse, true);
            ball.set_angvel(rotation, true);
        } else {
            // Effective moving boot. Match the desired normal speed through the
            // shared finite-mass contact law; keep tangential motion and spin.
            let incoming = ball.linvel();
            let normal = (dir * speed + UP * lift).normalize();
            let gain = (1. + STRIKE.restitution) / (1. + MASS / 7.);
            let mut boot = normal * (speed.hypot(lift) / gain);
            if plan.kind == "knock" {
                // The ball already rolls along with the runner.
                boot += normal * (normal.dot(incoming) * (1. - 1. / gain));
            }
            // Compensate for the tangential velocity already in the carried ball.
            // A shot is struck through the ball, whatever way it was rolling.
            let (allow, share) = if plan.kind == "shot" {
                (5., 0.9)
            } else {
                (2.2, 0.68)
            };
            let lateral = incoming - normal * normal.dot(incoming);
            let impulse = header::contact_impulse(incoming - boot, normal, STRIKE.restitution, 7.)
                - lateral.clamp_length_max(allow) * MASS * share;
            let impulse = if chip.is_some() {
                // Scooped from underneath: the run-up does not flatten it.
                (dir * speed + UP * lift - incoming) * MASS
            } else {
                impulse
            };
            ball.apply_impulse(impulse, true);
            ball.set_angvel(serve.map_or(spin + ball.angvel() * 0.08, |s| s.1), true);
        }
        if let Some(cross) = service {
            self.record_delivery(cross, ball);
        }
        self.booked = None;
        self.offside = if matches!(restart, Some("throw" | "goal_kick" | "corner")) {
            0
        } else {
            f.offside(team, p, &self.players) & !(1 << i)
        };
        self.owner = None;
        self.pending = plan.receiver;
        if !self.approach.is_some_and(aerial::Approach::diving) {
            self.approach =
                receiver.and_then(|j| self.read_cross(j, p, ball.linvel(), ball.angvel()));
            if let Some(a) = self.approach {
                self.data.aerials.push(a.attempt);
            }
        }
        self.last = i;
        self.since = self.tick;
        // A pushed ball has to get away before the same foot may take it again.
        self.locked = self.tick + if plan.kind == "knock" { 54 } else { 20 };
        if plan.kind == "shot" {
            self.data.shots[team] += 1;
            let range = f.z - p.dot(f.dir(team));
            self.data.mechanics.long_shots[team] += u32::from(range > 18.);
            let fast = self.won.is_some_and(|t| self.tick - t < 10 * HZ);
            self.data.mechanics.break_shots[team] += u32::from(fast && self.won_deep);
        } else if plan.kind == "knock" {
            self.data.mechanics.knocks[team] += 1;
            self.data.fitness[i].explode();
            self.delivery = Default::default();
        } else {
            self.data.passes[team] += 1;
            self.delivery = (
                plan.kind == "through",
                restart.is_none() && self.closest(i) < 3.,
                plan.kind == "cutback",
                plan.kind == "one_two",
            );
            self.data.mechanics.through[team] += u32::from(self.delivery.0);
            self.data.mechanics.pressed[team] += u32::from(self.delivery.1);
        }
        let served = restart.is_none() && matches!(plan.kind, "cross" | "cutback");
        self.crossing = served.then_some(p.x.signum());
        // A first-time volley can itself be parried before anyone controls it.
        self.box_play = (plan.kind == "shot" && self.box_play.is_some())
            .then_some(box_play::Phase::Volley(self.tick));
        if !self.legacy_physics
            && let Some(j) = receiver
        {
            self.start_runs(p, ball, j);
        }
        let tracked = plan.receiver.is_some_and(|j| {
            self.roles[j] == "overlap"
                && (self.players[j].pos - p).dot(f.dir(team)) > 1.
                && self.closest(j) < 3.5
        });
        if restart.is_none() {
            let m = &mut self.data.mechanics;
            m.cutbacks[team] += u32::from(plan.kind == "cutback");
            m.overlaps_tracked[team] += u32::from(tracked);
            m.overlaps[team] += u32::from(plan.receiver.is_some_and(|j| {
                self.roles[j] == "overlap" && (self.players[j].pos - p).dot(f.dir(team)) > 1.
            }));
        }
        // A deliberate ball to the own keeper has to be played with the feet.
        let back = !i.is_multiple_of(f.n) && plan.receiver == Some(team * f.n);
        // And once released the keeper may not pick it up again.
        self.fed = (back || i.is_multiple_of(f.n)).then_some(team);
        self.data.mechanics.back_passes[team] += u32::from(back);
        self.chase = (plan.kind == "knock").then_some(i);
        // Closed down on the wing: give it to someone near and go.
        self.wall = plan
            .receiver
            .filter(|_| restart.is_none() && plan.kind == "pass" && distance < 18.)
            .filter(|_| f.flank(team, flat(p)).is_some() && self.closest(i) < 3.)
            .map(|partner| Wall {
                giver: i,
                partner,
                from: flat(p),
                tick: self.tick,
            });
        if restart.is_none() {
            let m = &mut self.data.mechanics;
            m.one_twos[team] += u32::from(plan.kind == "one_two");
            m.cut_shots[team] += u32::from(plan.kind == "shot" && self.has_cut);
        }
        if served {
            let inside: Vec<_> = f
                .ids(team)
                .filter(|&j| {
                    let q = self.players[j].pos;
                    j != i && f.z - q.dot(f.dir(team)) < f.area() && q.x.abs() < f.box_width()
                })
                .collect();
            self.data.mechanics.box_arrivals[team] += inside.len() as u32;
            let marked = inside.iter().filter(|&&j| self.closest(j) < 2.5).count();
            self.data.mechanics.box_marked[team] += marked as u32;
        }
        self.log(plan.kind, team, Some(i), plan.receiver, p);
    }
    fn acquire(&mut self, i: usize, ball: &mut RigidBody) {
        let team = i / self.field.n;
        let p = ball.translation();
        let cushion = self.cushion.take().filter(|c| c.player == i);
        if cushion.is_some() {
            self.data.mechanics.body_traps_kept[team] += 1;
        }
        let from = cushion.map_or(self.last, |c| c.from);
        let passed = cushion.map_or(self.pending.is_some(), |c| c.passed);
        let kind = if from / self.field.n != team {
            "intercept"
        } else {
            "receive"
        };
        if passed && from != i && from / self.field.n == team {
            self.data.completed[team] += 1;
            self.data.mechanics.through_completed[team] += u32::from(self.delivery.0);
            self.data.mechanics.pressed_completed[team] += u32::from(self.delivery.1);
            self.data.mechanics.cutbacks_completed[team] += u32::from(self.delivery.2);
            self.data.mechanics.one_twos_completed[team] += u32::from(self.delivery.3);
        }
        if self.control.is_some_and(|t| t != team) {
            self.data.turnovers += 1;
            self.won = Some(self.tick);
            self.won_deep = p.dot(self.field.dir(team)) < 0.;
        }
        self.control = Some(team);
        self.crossing = None;
        self.box_play = None;
        self.at_byline = false;
        self.has_cut = false;
        self.rush = 0;
        if self.chase.take() == Some(i) {
            self.data.mechanics.knocks_won[team] += 1;
        }
        self.wall = self.wall.filter(|w| w.partner == i);
        self.owner = Some(i);
        self.last = i;
        self.pending = None;
        self.since = self.tick;
        self.offside = 0;
        self.log(kind, team, Some(i), None, p);
        if self.loose {
            self.log("second_ball", team, Some(i), None, p);
            self.loose = false;
        }
    }
    fn finish_hold(&mut self) {
        self.strike = None;
        if self.owner.is_some() {
            self.data.holds.push(self.tick - self.since);
        }
    }
    fn play_ball(&mut self, ball: &mut RigidBody) {
        self.check_booked();
        if self.swerve.is_some_and(|s| self.owner != Some(s.player)) {
            self.swerve = None;
        }
        let Some(i) = self.owner else { return };
        let p = ball.translation();
        let r = self.players[i];
        let f = self.field;
        let team = i / f.n;
        let age = self.tick - self.since;
        // At pace the ball runs further ahead, and still belongs to nobody else.
        let leash = match self.roles[i] {
            "rush" => 2.4,
            "check" | "turn" => 1.6,
            _ => 0.88,
        };
        if !self.held && (r.pos.distance(flat(p)) > leash || p.y > 0.48) {
            self.finish_hold();
            self.owner = None;
            self.since = self.tick;
            return;
        }
        self.data.possession[team] += 1;
        self.data.mechanics.shielding[team] += u32::from(self.roles[i] == "shield");
        self.data.mechanics.driving[team] += u32::from(self.roles[i] == "drive");
        if self.roles[i] == "rush" {
            self.rush += 1;
            self.data.mechanics.rushing[team] += 1;
            self.data.mechanics.rushes[team] += u32::from(self.rush == HZ);
        } else {
            self.rush = 0;
        }
        let byline = !self.held && i % f.n != 0 && f.byline(team, flat(p));
        if byline && !self.at_byline {
            self.at_byline = true;
            self.data.mechanics.bylines[team] += 1;
        }
        if self
            .strike
            .is_some_and(|(i, plan, t)| self.tick - t > 45 + self.backswing(i, plan.kind))
        {
            self.strike = None;
        }
        self.settle_swerve(p);
        if self.pilot[i].is_some()
            && self.live_carry(i).is_none()
            && let Some(s) = self.ordered_swerve(i)
        {
            self.swerve = Some(s);
        }
        if self.swerve.is_some() {
            return;
        }
        if self.held && age >= laws::HOLD && self.field.n == 11 {
            self.too_long(i, p);
            return;
        }
        if self.pilot[i].is_some() {
            self.serve_order(ball, i);
            if self.owner == Some(i) && self.held {
                self.carry_in_hands(ball, i);
            }
            return;
        }
        if self.serve_booked(i, p) {
            return;
        }
        let nearest = self.closest(i);
        if self.held && age == 96 && self.quiet(i) {
            self.put_down(ball, i);
            return;
        }
        if self.wall.is_some_and(|w| self.tick - w.tick > 3 * HZ) {
            self.wall = None;
        }
        let give = self.wall_pass(i, flat(p)).filter(|_| !self.held);
        let wait = self.patience(i, flat(p), give.is_some());
        // Closed down: play early, but only to a teammate who is really open.
        let early = !self.held && nearest < 2.2;
        if self.strike.is_none()
            && age >= 24
            && age.is_multiple_of(12)
            && r.pos.distance(flat(p)) < 0.54
            && let Some(ball) = self.counter_outlet(i, flat(p))
        {
            self.data.mechanics.launches[team] += 1;
            self.strike = Some((i, ball, self.tick));
            return;
        }
        self.settle_feint(p);
        if self.feint.is_some() {
            return;
        }
        if let Some(s) = self.try_swerve(i, flat(p)) {
            self.swerve = Some(s);
            self.swerves[i] = self.tick + 20 * HZ;
            return;
        }
        if self.strike.is_none()
            && age >= 30
            && age.is_multiple_of(12)
            && r.pos.distance(flat(p)) < 0.54
            && let Some(trick) = self.try_feint(i, flat(p))
        {
            self.feint = Some(trick);
            self.tricks[i] = self.tick + 180 * HZ;
            self.data.mechanics.feints[team] += 1;
            return;
        }
        if self.strike.is_none()
            && age >= 36
            && age.is_multiple_of(12)
            && give.is_none()
            // With nobody close the ball stays at the feet.
            && (self.roles[i] != "rush" || self.closest(i) < 3.)
            && r.pos.distance(flat(p)) < 0.54
            && let Some(push) = self.knock(i, flat(p))
        {
            self.strike = Some((i, push, self.tick));
            return;
        }
        if self.strike.is_none()
            && age >= if early { wait.min(54) } else { wait }
            // At pace the ball is only within reach for a moment.
            && age.is_multiple_of(if self.roles[i] == "rush" { 2 } else { 12 })
            && (self.held || r.pos.distance(flat(p)) < 0.54)
        {
            let mut plan = f.decide(i, p, &self.players, self.styles[team], None);
            if self.roles[i] == "cut" && plan.kind != "shot" {
                plan.kind = "carry";
            }
            if let Some(back) = give {
                plan = back;
            }
            if self.held {
                if let Some(out) = self.distribute(i, flat(p)) {
                    plan = out;
                } else if plan.kind == "carry" {
                    plan = self.clearance(i, flat(p));
                }
            }
            // Never dwell on it with an opponent coming.
            if i.is_multiple_of(f.n)
                && !self.held
                && nearest < 5.
                && (plan.kind == "carry" || f.lane(flat(p), plan.target, team, &self.players) < 1.)
            {
                plan = self.clearance(i, flat(p));
            }
            if plan.kind != "shot"
                && let Some(back) = self.back_pass(i, flat(p), plan)
            {
                plan = back;
            }
            if self.calibrated {
                plan = self.tempo_plan(i, flat(p), plan);
            }
            let ready = age >= wait
                || matches!(plan.kind, "pass" | "through")
                    && f.lane(flat(p), plan.target, team, &self.players) > 0.8
                    // Leave early when it gains ground or the ball is about
                    // to be lost. Otherwise keep it and look again.
                    && (nearest < 1.2 || (plan.target - p).dot(f.dir(team)) > 5.);
            if plan.kind != "carry" && ready {
                if self.held {
                    self.kick(ball, i, plan);
                } else {
                    self.strike = Some((i, plan, self.tick));
                }
                return;
            }
        }
        if self.held {
            self.carry_in_hands(ball, i);
        }
    }
    fn carry_in_hands(&self, ball: &mut RigidBody, i: usize) {
        let pose = self.pose(i);
        let dir = self.field.dir(i / self.field.n);
        let dest = (pose.points[5] + pose.points[6]) * 0.5 + dir * 0.13;
        ball.set_linvel(
            (dest - ball.translation()).clamp_length_max(DT * 3.) / DT,
            true,
        );
    }
}
/// A match that can be advanced one tick at a time.
struct Sim {
    c: Options,
    m: Match,
    world: PhysicsWorld,
    id: RigidBodyHandle,
    old: Vec<Rig>,
    next: Option<Restart>,
    tick: u32,
    /// First tick of the second half, and the last one of the match.
    half: u32,
    end: u32,
    /// The first half without stoppage time.
    regular: u32,
    extended: bool,
}
impl Sim {
    /// A copy that carries on from this very tick. The two pipelines are
    /// only workspaces, rebuilt on the next step.
    fn fork(&self) -> Self {
        let w = &self.world;
        Self {
            c: self.c,
            m: self.m.clone(),
            world: PhysicsWorld {
                gravity: w.gravity,
                integration_parameters: w.integration_parameters,
                physics_pipeline: Default::default(),
                collision_pipeline: Default::default(),
                islands: w.islands.clone(),
                broad_phase: w.broad_phase.clone(),
                narrow_phase: w.narrow_phase.clone(),
                bodies: w.bodies.clone(),
                colliders: w.colliders.clone(),
                impulse_joints: w.impulse_joints.clone(),
                multibody_joints: w.multibody_joints.clone(),
                soft_bodies: w.soft_bodies.clone(),
                ccd_solver: w.ccd_solver.clone(),
            },
            id: self.id,
            old: self.old.clone(),
            next: self.next,
            tick: self.tick,
            half: self.half,
            end: self.end,
            regular: self.regular,
            extended: self.extended,
        }
    }
    fn new(c: Options) -> Result<Self, &'static str> {
        let c = c.physics_modes();
        if c.cross_style.is_some() && (!c.full_physics || c.size != 11) {
            return Err("cross style requires 11-a-side full physics");
        }
        if c.legacy_physics && c.active_body {
            return Err("active body requires current physics");
        }
        if !matches!(c.size, 7 | 11) || !(4..=5400).contains(&c.seconds) {
            return Err("match size 7 or 11; seconds 4..5400");
        }
        if c.shapes
            .iter()
            .any(|shape| !matches!((c.size, *shape), (_, 0) | (7, 231 | 321) | (11, 433 | 442)))
        {
            return Err("7 players: 231 or 321; 11 players: 433 or 442");
        }
        let m = Match::new(c);
        let (world, id) = setup_pitch(Cross::default(), Some(m.field.z));
        let old = (0..2 * c.size).map(|i| m.pose(i)).collect();
        let next = Some(Restart::new("kickoff", c.red_starts as usize, V::ZERO));
        Ok(Self {
            c,
            m,
            world,
            id,
            old,
            next,
            tick: 0,
            half: c.seconds * HZ / 2,
            end: c.seconds * HZ,
            regular: c.seconds * HZ / 2,
            extended: false,
        })
    }
    fn done(&self) -> bool {
        self.tick > self.end
    }
    fn ball(&self) -> &RigidBody {
        &self.world.bodies[self.id]
    }
    /// Stoppage time, announced when the regular half is over.
    fn extend(&mut self) {
        let regular = self.regular;
        if !self.m.full {
            return;
        }
        if self.tick == regular && self.half == regular {
            let more = self.m.notes.added();
            self.added()[0] = more;
            self.half += more * HZ;
            self.end += more * HZ;
        } else if self.tick == self.end && !self.extended && !self.m.decider {
            let more = self.m.notes.added();
            self.added()[1] = more;
            self.end += more * HZ;
            self.extended = true;
        }
    }
    fn added(&mut self) -> &mut [u32; 2] {
        if self.m.laws.extra {
            &mut self.m.data.extra_added
        } else {
            &mut self.m.data.added
        }
    }
    /// Two more halves after a draw, a sixth of the match each.
    fn extra_time(&mut self, mut frames: Option<&mut Vec<Sample>>) {
        let part = self.c.seconds * HZ / 6;
        self.regular = self.tick + part;
        self.half = self.regular;
        self.end = self.half + part;
        self.extended = false;
        let m = &mut self.m;
        m.finish_hold();
        m.owner = None;
        m.late = None;
        m.dead = None;
        m.halt = None;
        m.laws.extra = true;
        m.field.half = 0;
        m.log("extra_time", 0, None, None, V::ZERO);
        for fit in &mut m.data.fitness {
            fit.rest(true);
        }
        let first = usize::from(self.c.red_starts);
        self.next = Some(Restart::new("kickoff", first, V::ZERO));
        while !self.done() {
            self.advance();
            if self.m.tick.is_multiple_of(4)
                && let Some(frames) = &mut frames
            {
                frames.push(self.sample());
            }
        }
    }
    /// Everybody stands still until the clock runs out.
    fn freeze(&mut self) {
        let call = Restart::new("kickoff", 0, V::ZERO);
        if self.m.halt.is_none() {
            self.m.stop(call, &mut self.world.bodies[self.id]);
        }
        if let Some(h) = &mut self.m.halt {
            h.until = u32::MAX;
        }
        self.next = None;
    }
    /// Replays end with a frame on the last second.
    fn pad(&mut self, frames: &mut Vec<Sample>) {
        while !self.tick.is_multiple_of(HZ) {
            self.advance();
            if self.m.tick.is_multiple_of(4) {
                frames.push(self.sample());
            }
        }
        self.c.seconds = self.tick / HZ;
        self.advance();
        frames.push(self.sample());
    }
    fn advance(&mut self) {
        self.extend();
        if self.m.data.abandoned.is_some() {
            self.freeze();
        }
        let half = self.half;
        let Sim {
            c,
            m,
            world,
            id,
            old,
            next,
            ..
        } = self;
        let (c, id, tick) = (*c, *id, self.tick);
        m.tick = tick;

        if tick == half && !m.decider && m.data.abandoned.is_none() {
            m.field.half = 1;
            m.halt = None;
            *next = Some(Restart::new(
                "halftime",
                usize::from(!c.red_starts),
                V::ZERO,
            ));
        }
        let ball = &mut world.bodies[id];
        if let Some(s) = next.take() {
            m.finish_hold();
            m.restart(s, ball);
            m.capture(old);
        }
        if let Some(h) = m.halt {
            m.settle(world, id);
            if m.full_physics {
                m.advance_skeletons();
            }
            m.capture(old);
            if tick >= h.until {
                m.halt = None;
                *next = Some(h.call);
            }
        } else if let Some(s) = m.dead {
            if let Some(other) = m.count_down(s) {
                m.dead = None;
                *next = Some(other);
            } else if tick - m.since >= m.wait(s.kind) {
                let plan = m.routine.as_ref().map_or_else(
                    || {
                        m.field
                            .decide(m.last, s.spot, &m.players, m.styles[s.team], Some(s.kind))
                    },
                    |r| r.plan,
                );
                m.control = Some(s.team);
                m.kick(ball, m.last, plan);
            } else {
                let left = m.wait(s.kind) - (tick - m.since);
                m.stir(left);
                m.lift_throw(s, left, &mut world.bodies[id]);
            }
            if m.routine.is_some() {
                m.capture(old);
            }
        } else {
            *next = m.live(world, id, old);
            if let Some(s) = *next
                && s.kind == "goal"
            {
                m.notes.lost += 30;
                let headed = !m.decider && m.headed == Some(1 - s.team);
                let points = if headed { HEADED } else { 1 };
                m.data.mechanics.headed_goals[1 - s.team] += u32::from(headed);
                if m.decider {
                    m.data.shootout[1 - s.team] += 1;
                } else {
                    m.data.score[1 - s.team] += points;
                }
                let quick = m
                    .served
                    .is_some_and(|(team, t)| team != s.team && tick - t < 10 * HZ);
                m.data.mechanics.set_piece_goals[1 - s.team] += u32::from(quick);
                let spot = m.routine.as_ref().is_some_and(|r| r.kind == "penalty");
                m.data.mechanics.penalties_scored[1 - s.team] += u32::from(spot);
                m.log(
                    "goal",
                    1 - s.team,
                    Some(m.trial.map_or(m.last, |t| t.0)),
                    None,
                    world.bodies[id].translation(),
                );
                if let Some(e) = m.data.events.last_mut() {
                    e.points = Some(points);
                }
            }
            if let Some(s) = *next
                && (Match::aftermath(s.kind) > 0 || m.dive.is_some())
            {
                m.stop(s, &mut world.bodies[id]);
                *next = None;
            }
        }
        m.advance_bodies();
        self.tick += 1;
    }
    fn sample(&self) -> Sample {
        let m = &self.m;
        Sample {
            tick: m.tick,
            ball: self.ball().translation().to_array(),
            owner: m.owner,
            balance: m.players.iter().map(|r| r.balance).collect(),
            energy: m.data.fitness.iter().map(|a| a.energy).collect(),
            strides: m.players.iter().map(Runner::strides).collect(),
            reactions: m.reactions(),
            drives: m.drive_samples(),
            skeletons: m.skeleton_samples(),
            players: (0..2 * self.c.size).map(|i| m.pose(i).snapshot()).collect(),
        }
    }
    // Advantage can leave a card pending when the clock expires. Resolve
    // it before choosing a winner, extra-time lineup or penalty order.
    fn close_period(&mut self) {
        if !self.m.composure || self.m.data.abandoned.is_some() {
            return;
        }
        self.m.show_cards(self.ball().translation());
        for i in std::mem::take(&mut self.m.notes.leaving) {
            self.m.leave(i);
        }
    }
    /// The match is over: who won? Draws go to penalties if they have to.
    fn settle(&mut self, mut frames: Option<&mut Vec<Sample>>) -> Option<usize> {
        let ahead = |s: [u32; 2]| (s[0] != s[1]).then(|| usize::from(s[1] > s[0]));
        if self.m.data.winner.is_none() {
            self.close_period();
            let total = |s: &Self| {
                let (score, first) = (s.m.data.score, s.c.aggregate);
                ahead([score[0] + first[0], score[1] + first[1]])
            };
            let forfeit = |s: &Self| s.m.data.abandoned.map(|team| 1 - team);
            let penalties = match self.c.stage {
                Stage::Auto => self.m.full || self.c.decide && self.c.size == 11,
                Stage::League => false,
                Stage::Cup => self.c.size == 11,
            };
            let mut winner = forfeit(self).or(total(self));
            if winner.is_none() && self.c.stage == Stage::Cup {
                self.extra_time(frames.as_deref_mut());
                self.close_period();
                winner = forfeit(self).or(total(self));
                if winner.is_some()
                    && let Some(frames) = frames.as_deref_mut()
                {
                    self.freeze();
                    self.pad(frames);
                }
            }
            if winner.is_none() && penalties {
                self.shootout(5, true, frames);
                winner = ahead(self.m.data.shootout);
            }
            self.m.data.winner = winner;
        }
        self.m.data.winner
    }
    fn finish(mut self, frames: Vec<Sample>) -> Game {
        let p = self.ball().translation();
        let team = self.m.last / self.c.size;
        self.m.log("fulltime", team, None, None, p);
        Game {
            options: self.c,
            pitch: self.m.field,
            outcome: self.m.data,
            frames,
        }
    }
}
pub fn simulate(c: Options, record: bool) -> Result<Game, &'static str> {
    simulate_with(c, record, [None, None])
}
/// The same with learned penalties for one side or both.
pub fn simulate_with(
    c: Options,
    record: bool,
    books: [Option<penalty::Book>; 2],
) -> Result<Game, &'static str> {
    if record && c.seconds > 300 {
        return Err("replay limit 300 seconds; omit --replay for longer matches");
    }
    let mut sim = Sim::new(c)?;
    sim.m.books = books;
    if record {
        sim.m.record_reactions();
    }
    let mut frames = Vec::new();
    while !sim.done() {
        sim.advance();
        if record && sim.m.tick.is_multiple_of(4) {
            frames.push(sim.sample());
        }
    }
    sim.settle(record.then_some(&mut frames));
    Ok(sim.finish(frames))
}

/// A replay of `length` seconds out of a longer match, from second `from` on.
/// The outcome holds what happened in that time, and the score before it.
pub fn excerpt(
    c: Options,
    from: u32,
    length: u32,
    books: [Option<penalty::Book>; 2],
) -> Result<Game, &'static str> {
    if !(4..=300).contains(&length) {
        return Err("an excerpt lasts 4 to 300 seconds");
    }
    let mut sim = Sim::new(c)?;
    sim.m.books = books;
    sim.m.record_reactions();
    let (first, last) = (from * HZ, (from + length) * HZ);
    let mut frames = Vec::new();
    while !sim.done() && sim.tick <= last {
        sim.advance();
        if sim.m.tick >= first && sim.m.tick.is_multiple_of(4) {
            frames.push(sim.sample());
        }
    }
    if frames.len() as u32 != length * 30 + 1 {
        return Err("the match is over before the excerpt ends");
    }
    let mut game = sim.finish(frames);
    game.options.seconds = length;
    for s in &mut game.frames {
        s.tick -= first;
    }
    let data = &mut game.outcome;
    data.events
        .retain(|e| e.tick >= first || matches!(e.kind, "goal"));
    for e in &mut data.events {
        e.tick = e.tick.saturating_sub(first);
    }
    data.services.retain(|s| s.tick >= first);
    data.services.iter_mut().for_each(|s| s.shift(first));
    data.aerials.retain(|a| a.tick >= first);
    for a in &mut data.aerials {
        a.tick -= first;
        a.meet -= first;
    }
    data.open_crosses.retain(|a| a.tick >= first);
    for a in &mut data.open_crosses {
        a.tick -= first;
    }
    data.box_runs.retain(|a| a.tick >= first);
    for a in &mut data.box_runs {
        a.tick -= first;
    }
    data.pursuits.retain(|a| a.tick >= first);
    for a in &mut data.pursuits {
        a.tick -= first;
    }
    data.contacts.retain(|c| c.tick >= first);
    for c in &mut data.contacts {
        c.tick -= first;
    }
    Ok(game)
}

#[cfg(test)]
mod law_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod realism_tests;
