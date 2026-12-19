//! Level 201 from its start to its end (openspec AU.53, with AS.160's and
//! AS.136's halves for it), headless with guacamole's host on the TV's
//! listing for the level: Eruptor joined at its start, its intro skipped as
//! a player skips it, then walked on the stick stretch by stretch along its
//! way, fighting what its triggers wake, to the arena's outro and the level
//! change into the hub. Ignored by default; they read `GUAC_GIANTS_DUMP`
//! (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_level_201 -- --ignored --nocapture`
//!
//! The walk runs once and every test reads what it recorded. No recording of
//! 201 exists: every step is the level's own scripts on the TV's listing. A
//! hero under 60 health is topped up to 200 where his scripts hold it, as
//! the Mac's run does through `/api/_test/tv/health` (AU.35 keeps the
//! starting difficulty at 1), and each top-up is counted.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::OnceLock;

use guac_motion::stick::Stick;
use guac_script::{Handle, Mode, Value};
use guacamole::script_engine::Pad;

mod common;

use common::*;

const LEVEL_201: &str = "level_201";

/// Level 201's way, stretch by stretch, as the Mac's driver walks it:
/// `w x z` walks to within 1 m (his first attack while held up), `h x z n`
/// holds the stick toward a point `n` steps, `push x z n` likewise into a
/// block, `k x z block n` holds it toward a point as a kid pushes a block,
/// until `block` has moved `n` times (once with no `n`) and come to rest,
/// then a half second more (openspec AS.219: a push timed in steps lands
/// only if he coasts into the block, which a hand on the Mac doesn't
/// always), `s n` stands, `t n` taps the fourth action every 10 steps (a
/// door's prompt) until a scene starts, `m n` mashes it, `a n` attacks every 7 steps, `f r n`
/// fights the awake foes within `r` m on his storey for at most `n` steps,
/// `cs` waits out a scene. A fight is followed by a walk to where this walk's
/// fight ended, so the Mac's driver, whose chase wanders off it, goes on
/// from the same place. The plateau's fight goes on to (122.0, -140.3)
/// before its walk west (openspec AS.815): with a hero's aim taken from
/// where he and his foes stand, his lobs land and that fight ends further
/// south, where the straight line west is blocked at (120.5, -143.3) (a
/// stick on eight headings there moves him on four, so the spot is left).
/// The push yard's last fight keeps to 15 m (openspec AS.3039: with the
/// Titan boulders' script running, a foe the 40 m one chased drew him 38 m
/// west through the yard, shoving its first block out of turn).
const WAY: [(&str, &str); 18] = [
    (
        "the landing to Setup_001",
        "w 157 -168; w 156 -171; w 144 -170; f 40 3000; w 135.1 -166.5; w 130 -168; f 40 2000; w 130.3 -167.8; w 124 -150; f 40 2000; w 108.6 -162.0; w 109 -152; w 109.2 -148.2; w 107.8 -145.8; w 103.8 -145.8; w 101.8 -147.8; w 101.8 -151.8; w 101.8 -155.8; w 101.8 -159.8; w 103.2 -162.2; w 104.2 -165.2; w 104.2 -169.2; w 104.2 -173.2; w 104.2 -174.8; f 45 5000; w 98.3 -174.7",
    ),
    (
        "round the plateau to its key",
        "w 99.8 -175.2; w 95.8 -175.2; w 93.8 -177.2; w 93.8 -181.2; w 94.2 -184.8; w 96.2 -186.2; w 96.8 -186.2; w 100.2 -186.8; w 103.8 -187.2; w 107.8 -187.2; w 111.8 -187.2; w 115.8 -187.2; w 116.8 -188.2; s 120; w 119.8 -186.8; w 120.8 -183.8; w 122.2 -181.2; w 122.8 -179.8; w 123.8 -178.8; w 125.2 -176.2; w 125.2 -172.2; w 125.2 -168.2; w 125.2 -166.8; s 200; w 124 -150; f 45 4000; w 122.0 -140.3; w 119.0 -141.6; w 126.4 -138.5",
    ),
    (
        "Setup_002's door and its fights",
        "w 121.2 -138.8; w 117.2 -138.8; w 113.2 -138.8; w 109.2 -138.8; w 105.8 -139.2; w 105.2 -142.8; w 101.8 -143.2; w 98.8 -144.2; w 98.8 -148.2; w 98.8 -152.2; w 98.8 -156.2; w 98.8 -160.2; w 98.8 -164.2; w 98.8 -168.2; w 98.8 -172.2; w 96.8 -174.2; w 92.8 -174.2; w 88.8 -174.2; w 88.2 -170.8; w 88.2 -166.8; w 88.2 -162.8; w 88.2 -158.8; w 88.2 -155.8; s 100; f 40 3000; w 88.1 -141.2; w 88.2 -151.2; w 88.2 -147.2; w 88.2 -143.2; w 91 -141; t 40; s 100; f 40 5000; w 89.6 -118.8; s 200",
    ),
    (
        "down to the push blocks",
        "w 90 -132; w 85.8 -131.8; w 81.8 -131.8; w 77.8 -131.8; w 76.2 -134.2; w 76.2 -138.2; w 76.2 -142.2; w 76.2 -146.2; w 76.2 -150.2; w 76.2 -150.8; s 60; f 40 3000; w 76.1 -150.9; w 76.2 -155.2; w 76.2 -159.2; w 76.2 -163.2; w 76.8 -164.8; s 60; f 40 3000; w 69.3 -153.7; w 76.8 -169.2; w 74.2 -170.8; w 72.8 -173.2; w 68.8 -173.2; w 64.8 -173.2; w 60.8 -173.2; w 59.8 -170.2; w 59.8 -166.2; w 59.8 -162.2; w 59.8 -158.2; w 59.8 -154.2; w 59.8 -150.2; w 59.8 -148.8; s 60; f 15 2000; w 53.9 -147.9",
    ),
    (
        "the push blocks, the practice pit and its waves",
        "w 60 -151; k 60 -130 Push_Block_Template_1_b 2; w 60 -147.2; w 58.3 -147.2; push 40 -147.2 300; w 55.3 -146.8; k 55.2 -120 Push_Block_Template_1_d 2; w 55.3 -142; w 52 -142.8; w 45 -142.5; w 40.8 -142.2; w 36.8 -142.2; w 35.2 -144.8; w 34.2 -147.8; w 33.8 -151.2; w 30.2 -151.8; w 29.8 -149.2; w 29.8 -148.2; w 27.8 -146.2; w 25.2 -144.8; w 21.8 -144.2; w 18.8 -143.2; w 18.8 -139.2; w 17.2 -139.2; w 14.8 -139.2; w 10.8 -139.2; w 6.8 -139.2; w 2.8 -139.2; w 2.8 -136.8; s 60; f 40 3000; w 7.5 -137.7; cs; s 120; f 40 4000; w 6.2 -135.5; cs; s 120; f 40 4000; w 6.2 -135.5; cs; s 120; f 40 4000; w 6.2 -135.5; cs; s 200",
    ),
    (
        "past the first gate to the house on the mound",
        "w 6.7 -135.6; w 2.2 -135.8; w -1.8 -135.8; w -4.8 -136.8; w -4.8 -140.8; w -4.8 -144.8; w -4.8 -148.8; w -6.2 -151.2; w -7.8 -153.8; w -10.8 -154.8; w -13.2 -156.2; w -16.8 -156.8; w -20.8 -156.8; w -24.8 -156.8; w -26.2 -154.2; w -26.2 -150.2; w -26.2 -146.2; w -26.2 -142.2; w -26.2 -138.2; w -22.2 -138.2; w -19.2 -139.2; w -19.2 -143.2; w -17.8 -145.8; w -16.2 -145.8; s 60; w -19.2 -144.2; w -19.2 -140.2; w -21.2 -138.2; w -25.2 -138.2; w -26.2 -141.2; w -26.2 -145.2; w -26.2 -149.2; w -26.2 -153.2; w -26.2 -157.2; w -26.2 -161.2; w -26.2 -165.2; w -26.2 -169.2; w -26.2 -173.2; w -26.2 -177.2; w -24.8 -179.8; w -22.2 -181.2; w -22.2 -185.2; w -20.2 -187.2; w -19.8 -190.8; w -19.8 -194.8; w -20.2 -198.2; w -22.2 -200.2; w -22.2 -203.2; s 60; w -32.5 -210.1; h -40.7 -211 120; s 300",
    ),
    (
        "the house's room and its key",
        "s 60; f 30 4000; w 376.6 206.8; w 385 222; w 374 225; t 40; s 200; w 374 219; w 360 220; w 357 220; s 60; w 372 219; w 392 212; w 405 211.2; h 412 211.2 120; s 300",
    ),
    (
        "Setup_003B and the first door",
        "w -22.2 -203.2; s 60; f 40 3000; w -22.2 -203.2; w -22.2 -200.2; w -20.2 -198.2; w -19.8 -194.8; w -19.8 -190.8; w -20.2 -187.2; w -20.1 -184.4; s 60; f 40 3000; w -16.5 -156.2; w -22.2 -181.8; w -24.2 -179.8; w -25.8 -177.2; w -25.8 -173.2; w -25.8 -169.2; w -25.8 -165.8; s 60; f 40 4000; w -20.7 -155.2; w -30.2 -165.8; w -34.2 -165.8; w -38.2 -165.8; w -42.2 -165.8; w -46.2 -165.8; w -47.8 -163.2; w -47.8 -159.2; t 40; s 300",
    ),
    (
        "Setup_004, the eyeball door and the bridge",
        "w -51.8 -159.8; w -55.8 -159.8; w -59.8 -159.8; w -62.2 -161.2; w -62.2 -162.8; s 60; f 40 3000; w -62.0 -162.8; w -66.8 -162.8; w -70.8 -162.8; w -71.2 -159.2; w -72.2 -156.2; w -72.2 -152.2; w -72.2 -150.8; h -74.4 -150.6 15; a 200; s 60; w -72.2 -155.2; w -71.2 -158.2; w -71.8 -161.8; w -75.8 -161.8; w -79.8 -161.8; w -83.8 -161.8; w -85.8 -159.8; w -85.8 -155.8; w -85.8 -151.8; w -85.8 -147.8; w -85.8 -143.8; w -85.8 -139.8; w -85.2 -136.2; w -86.8 -133.8; w -88.2 -131.2; w -88.8 -127.8; w -88.8 -123.8; w -88.8 -122.8; w -91.8 -122.8; w -93.2 -120.2; w -94.8 -117.8; w -94.8 -113.8; s 60; f 50 5000; w -83.3 -107.7; w -99.2 -113.8; w -103.2 -113.8; w -105.8 -112.2; w -105.8 -108.2; w -105.8 -104.2; w -105.8 -100.2; w -105.8 -96.2; w -105.8 -92.2; w -105.8 -89.2; s 60; cs; s 200",
    ),
    (
        "the channel: the first block",
        "s 600; w -113.2 -75.2; w -113.2 -71.2; w -113.2 -67.2; w -113.2 -63.2; w -113.2 -59.2; w -113.2 -55.2; w -113.2 -51.2; w -113.2 -50.8; k -113.2 -30 Push_Block_Template(10); w -113.2 -45; w -113.2 -38; k -113.2 -10 EPush_Block_Template_Stack_Top; s 200",
    ),
    (
        "the channel: the side blocks",
        "w -113.2 -33; w -117.8 -31; w -117.8 -22.7; w -112 -22.7; k -80 -22.7 Push_Block_Template(7); w -117.8 -22.7; w -117.8 -31; w -113.2 -33; k -113.2 -10 EPush_Block_Template_Stack_Top; w -117.8 -31; w -117.8 -22.7",
    ),
    (
        "the channel: the top block on to the dam",
        "k -80 -22.7 EPush_Block_Template_Stack_Top 3; w -100 -22.7; w -94 -24; s 60",
    ),
    (
        "the second house's room and its key, the fourth door",
        "w -108 -22.7; w -100 -22.7; w -94 -24; w -86 -27; w -84.7 -28; s 60; w -94 -24; w -100.9 -23; w -107.6 -23.4; w -113.2 -26; w -113.2 -33; w -113.2 -38; w -113.2 -46; w -113.2 -50; w -113.2 -54.2; w -113.2 -58.2; w -113.2 -62.2; w -113.2 -66.2; w -113.2 -70.2; w -113.2 -74.2; w -110.2 -75.2; w -106.2 -75.2; w -102.2 -75.2; w -98.2 -75.2; w -96.8 -75.2; h -89.7 -77 120; s 300; w 392 212; w 385 222; w 375 221; s 30; t 40; s 200; w 374 219; w 360 220; w 357 220.4; s 60; w 372 219; w 392 212; w 405 211.2; h 412 211.2 120; s 300; w -97.2 -73.8; w -97.2 -69.8; w -97.2 -65.8; w -97.2 -61.8; w -95.8 -59.8; t 40; s 300",
    ),
    (
        "the channel: the blocks behind the fourth door",
        "w -93.2 -58.2; w -90.8 -56.8; w -90.6 -51.5; push -90.6 -30 60; s 200; w -90.6 -51.5; push -90.6 -30 60; s 200",
    ),
    (
        "the channel: the stack and the special block",
        "w -90.6 -46; w -90.6 -41; push -90.6 0 120; s 200; w -90.6 -30; push -90.6 0 120; s 200; w -94 -28; w -97 -28; w -100 -28; w -99.7 -27; push -99.7 0 200; s 200; w -103.6 -13; w -103.6 -9; push -80 -9 120; s 200",
    ),
    (
        "the second door and Setup_005's fight",
        "w -101 -12; w -100.5 -20; w -100.5 -26; w -101.5 -30.8; w -102.2 -34.8; w -102.2 -38.8; w -102.2 -42.8; w -102.8 -46.2; w -103.8 -49.2; w -104.8 -51.8; w -104.8 -56.2; w -103.2 -58.8; w -99.2 -58.8; w -95.2 -58.8; w -92.2 -57.8; w -89.8 -56.2; w -89.8 -52.2; w -90.8 -50.8; w -90.6 -46; w -90.6 -40; w -90.6 -34; w -90.6 -28; w -90.6 -23.5; push -90.6 0 60; s 200; w -91.5 -21; s 60; f 30 2000; w -91.5 -21.2; w -92 -14; w -92 -9; w -90.6 -5.7; s 60; f 40 5000; w -83.4 36.9; f 60 5000; w -83.4 36.9; cs; s 200",
    ),
    (
        "the fifth gate, the eyeballs and the arena's intro",
        "w -94.2 -4.8; w -96.2 -2.8; w -98.8 -1.2; w -102.2 -0.8; w -105.8 -0.2; w -105.8 3.8; w -105.8 7.8; w -106.2 11.2; w -107.8 13.8; w -109.2 16.2; w -110.8 18.2; w -110.7 24; w -110.7 26; w -115.2 26.2; w -119.2 26.2; w -123.2 26.2; w -127.2 26.2; w -131.2 26.2; w -135.2 26.2; w -139.2 26.2; w -143.2 26.2; w -147.2 26.2; w -151.2 26.2; w -155.2 26.2; w -159.2 26.2; w -163.2 26.2; w -167.2 26.2; w -169.8 24.8; w -172.2 23.2; w -174.2 21.2; w -175.8 22.2; h -180.3 20.7 20; a 150; s 30; w -173.2 22.2; w -171.2 24.2; w -168.2 25.2; w -165.2 26.2; w -162.8 27.8; w -162.8 31.8; w -160.2 32.2; h -158.6 34.3 20; a 150; w -162.8 30.2; w -163.2 26.8; w -166.8 26.2; w -168.2 28.8; w -172.2 28.8; w -175.8 29.2; w -175.8 33.2; w -175.8 37.2; w -175.8 41.2; s 120; cs; s 200; f 60 6000; w -182.4 88.2; cs; s 200; f 60 6000; w -187.6 66.4; cs; s 200; f 60 6000; w -202.9 69.1; cs; s 300",
    ),
    (
        "the arena's battle to its outro",
        "s 200; f 45 3600; cs; s 200; f 45 3600; cs; s 200; f 45 3600; cs; s 200; f 45 3600; cs; s 200; cs; s 600",
    ),
];

/// How far past a block's middle a kid's push aims, metres (openspec
/// AS.219): near enough that he comes back onto its line as he pushes,
/// where an aim 20 m out let him drift a metre and more off it, round the
/// dam's south side into the channel once the top block was down.
const KID_AIM: f32 = 5.0;

/// Half a push block's side across the ground, metres: its script makes
/// it 15 ft square.
const BLOCK_HALF: f32 = 15.0 * 0.3048 / 2.0;

/// The placements whose behaviour, wake and range the walk records: the
/// setups' controllers, the life wall's controller and its two triggers,
/// what the first trigger takes off at the start, the arena's script and
/// the Hermit's gate; the channel's side blocks, the two blocks they wake
/// and the activator between them (openspec AS.219).
const WATCHED: [&str; 22] = [
    "Setup_001_Controller",
    "Setup_002_Controller",
    "Setup_002_Controller_Helper",
    "Setup_003_Controller",
    "Setup_003_Controller_Helper",
    "Setup_003B_Controller",
    "Setup_004_Controller",
    "Setup_005_Controller",
    "ElementalWallController_life",
    "Special_Activate_Life_wall",
    "Special_Remove_Life_Wall",
    "Flynn",
    "Cali NPC",
    "Landing_Pod",
    "201_Intro_Arena_Fight_Controller",
    "castleArena_script",
    "hermitGate",
    "Push_Block_Template(7)",
    "EPush_Block_Template_Stack_Top",
    "Activator_Special_Block",
    "Special_Push_Block",
    "Special_Push_Block(1)",
];

/// A watched placement's state at a step it changed.
#[derive(Debug, Clone, PartialEq)]
struct State {
    step: u32,
    name: &'static str,
    /// Its behaviour, `removed` once taken off, `-` with no script.
    behaviour: String,
    awake: bool,
    range: f32,
}

/// An enemy intro's card: the steps it stood, its string's object by name
/// and a hash of its line read at run time (no line is in the tree), and
/// the scene it stood in.
#[derive(Debug, Clone)]
struct Card {
    from: u32,
    to: u32,
    string: Option<String>,
    line: u64,
    scene: Option<String>,
}

impl Card {
    fn seconds(&self) -> f32 {
        (self.to - self.from) as f32 / 60.0
    }
}

/// What the walk did.
#[derive(Debug, Default)]
struct Walked {
    /// Each stretch's name, the step it ended at and whether he got there.
    stretches: Vec<(&'static str, u32, bool)>,
    stops: Vec<String>,
    /// Each top-up's step and the health it found.
    topups: Vec<(u32, f32)>,
    states: Vec<State>,
    /// Each cutscene's name and the steps it played.
    scenes: Vec<(String, u32, u32)>,
    cards: Vec<Card>,
    /// Each fight's way across the ground, every quarter second from where
    /// it began: what the Mac's driver follows after its own fight there.
    fights: Vec<Vec<[f32; 2]>>,
    level_change: Option<String>,
    steps: u32,
    seconds: f64,
    /// The pits' jump pads after each stretch: whether each is off.
    pads: Vec<(&'static str, [bool; 2])>,
    /// Brock in the practice pit's last scene (AS.187), each step from its
    /// start to [`PP_AFTER`] steps past its end: where he stands, whether
    /// the scene still plays.
    brock: Vec<(u32, [f32; 3], bool)>,
    /// Each kid's push (`k`, openspec AS.219), in order.
    pushes: Vec<Pushed>,
    /// Each stretch's name and the hero's lowest height on it.
    lowest: Vec<(&'static str, f32)>,
    /// The hero's lowest height since the stretch began.
    low: Option<f32>,
    /// Each fight gate's opening with its blocked-by-combat mark (openspec
    /// AS.447): the gate, the step its spikes start down, its mark, and the
    /// step the mark went.
    marks: Vec<(String, u32, Handle, Option<u32>)>,
    /// Each step of the heavy elf's reveal (openspec AS.171): the scripts'
    /// eye, the way it looks and where the heavy elf stands.
    reveal: Vec<RevealStep>,
    /// Every scripted placement but a creature, wake by wake (openspec
    /// AS.3566): the walk goes back past what it opened (the house rooms'
    /// returns, the channel walked back to the second house).
    sleepers: common::sleepers::Sleepers,
}

/// One step of the heavy elf's reveal: the step, the scripts' eye, the way
/// it looks and where the heavy elf stands.
#[derive(Debug, Clone, Copy)]
struct RevealStep {
    step: u32,
    eye: [f32; 3],
    look: [f32; 3],
    elf: Option<[f32; 3]>,
}

/// A kid's push: the block, each move's first step and where it came to
/// rest, and whether it was taken off by the end of the hold.
#[derive(Debug, Clone)]
struct Pushed {
    block: String,
    moves: Vec<(u32, [f32; 3])>,
    off: bool,
}

/// The practice pit's last scene, whose camera's scene jumps Brock off the
/// yard to the landing below (AS.187), and how long past it the walk
/// follows him.
const PP_SCENE: &str = "IGC PP Macro";
const PP_AFTER: u32 = 120;
/// Brock's placement in the practice pit's scenes, and the waypoints of
/// his way through them (`PP Brock WP`).
const BROCK_NPC: &str = "Brock NPC";
const BROCK_WAY: &str = "PP Brock WP";

/// The jump pads the walk records, the one in the pit below the landing's
/// yard and the one in the pit off the grass the bridge drops him on.
const PIT_PADS: [&str; 2] = ["PvP_JumpPad_NORMAL(2)", "PvP_JumpPad_NORMAL(4)"];

impl Walked {
    /// The states `name` went through, in order.
    fn of(&self, name: &str) -> Vec<&State> {
        self.states.iter().filter(|s| s.name == name).collect()
    }

    /// The step `name` was taken off, if it was.
    fn removed(&self, name: &str) -> Option<u32> {
        self.of(name)
            .into_iter()
            .find(|s| s.behaviour == "removed")
            .map(|s| s.step)
    }

    /// The first step the scene named `name` played.
    fn scene(&self, name: &str) -> Option<(u32, u32)> {
        self.scenes
            .iter()
            .find(|(n, _, _)| n == name)
            .map(|&(_, a, b)| (a, b))
    }
}

fn is_foe(name: &str) -> bool {
    (name.starts_with("Enemy_") || name.starts_with("ChompySpawner"))
        && !name.contains("Shoulder")
        && !name.contains("Helmet")
        && !name.contains("Spawner_Pod")
}

fn line_hash(line: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    line.hash(&mut h);
    h.finish()
}

/// The walk's recorder and its stick.
struct Walker {
    run: Run,
    walked: Walked,
    watched: Vec<(&'static str, Handle)>,
    last: HashMap<Handle, State>,
    /// The level's spike gates and whether each was lowering last step.
    gates: Vec<(String, Handle, bool)>,
    card: Option<Card>,
    scene: Option<(String, u32)>,
}

/// The level's spike gates by name and handle, none lowering yet.
fn spike_gates(run: &Run) -> Vec<(String, Handle, bool)> {
    run.files
        .placed
        .iter()
        .filter(|p| p.obj.unit == LEVEL && p.name.starts_with("Spike_Gate"))
        .filter_map(|p| Some((p.name.clone(), *run.handles.get(&p.obj)?, false)))
        .collect()
}

impl Walker {
    /// Each gate whose spikes start down this step, with the mark its
    /// `lock art` holds; each mark noted the step it goes (openspec AS.447).
    fn watch_marks(&mut self) {
        let steps = self.run.steps;
        for k in 0..self.gates.len() {
            let h = self.gates[k].1;
            let id = self.run.vm.placement_of(h);
            let lowering = id.and_then(|id| self.run.vm.behaviour(id)) == Some("lower spikes");
            if lowering && !self.gates[k].2 {
                let mark = id
                    .and_then(|id| self.run.vm.local(id, "lock art"))
                    .map(|v| self.run.vm.value(v));
                if let Some(Value::Entity(m)) = mark {
                    let name = self.gates[k].0.clone();
                    self.walked.marks.push((name, steps, m, None));
                }
            }
            self.gates[k].2 = lowering;
        }
        for mark in self.walked.marks.iter_mut().filter(|m| m.3.is_none()) {
            if self.run.world.actor(mark.2).is_none_or(|a| a.removed) {
                mark.3 = Some(steps);
            }
        }
    }

    fn state(&self, name: &'static str, h: Handle) -> State {
        let run = &self.run;
        let behaviour = match run.vm.placement_of(h) {
            None => "-".to_owned(),
            Some(id) if run.vm.removed(id) => "removed".to_owned(),
            Some(id) => run.vm.behaviour(id).unwrap_or("?").to_ascii_lowercase(),
        };
        let actor = run.world.actor(h);
        State {
            step: run.steps,
            name,
            behaviour: if actor.is_some_and(|a| a.removed) {
                "removed".to_owned()
            } else {
                behaviour
            },
            awake: actor.is_some_and(|a| a.active),
            range: actor.map_or(0.0, |a| a.range),
        }
    }

    /// One step with `stick` and `actions` held, recorded.
    fn step(&mut self, stick: Stick, actions: [bool; 4]) {
        self.run.bench.pads[0] = Pad {
            stick,
            actions,
            connected: true,
        };
        let stops = self.run.step_play().unwrap_or_else(|h| panic!("{h}"));
        self.walked.sleepers.record(&self.run);
        let y = self.run.hero().pivot.y;
        self.walked.low = Some(self.walked.low.map_or(y, |l| l.min(y)));
        self.walked.stops.extend(
            stops
                .iter()
                .map(|h| format!("step {}: {h}", self.run.steps)),
        );
        for k in 0..self.watched.len() {
            let (name, h) = self.watched[k];
            let now = self.state(name, h);
            let changed = self.last.get(&h).is_none_or(|l| {
                (l.behaviour.as_str(), l.awake, l.range)
                    != (now.behaviour.as_str(), now.awake, now.range)
            });
            if changed {
                self.walked.states.push(now.clone());
                self.last.insert(h, now);
            }
        }
        self.watch_marks();
        let steps = self.run.steps;
        let scene = cutscene_name(&self.run);
        if scene.as_deref() == Some("IGC_Elf_Heavy_Reveal") {
            let v = self.run.world.viewport();
            let elf = self
                .run
                .world
                .creatures()
                .into_iter()
                .chain(self.run.world.clones())
                .filter(|h| self.run.world.name(*h) == "Enemy_Elf_Heavy_S2")
                .filter_map(|h| self.run.world.actor(h).filter(|a| !a.removed))
                .map(|a| a.position.to_array())
                .next();
            self.walked.reveal.push(RevealStep {
                step: self.run.steps,
                eye: v.eye.to_array(),
                look: v.forward().to_array(),
                elf,
            });
        }
        let up = guacamole::announcements::enemy_card(&self.run.vm, &self.run.world);
        let string = up.as_ref().and_then(|c| match c.string {
            guac_script::Value::Object(o) => self.run.vm.program().name_of(o).map(str::to_owned),
            _ => None,
        });
        let line = up.and_then(|c| c.text).map(|t| line_hash(&t));
        match (&mut self.card, line) {
            (Some(c), Some(l)) if c.line == l => c.to = steps,
            (card, line) => {
                if let Some(c) = card.take() {
                    self.walked.cards.push(c);
                }
                *card = line.map(|line| Card {
                    from: steps,
                    to: steps,
                    string,
                    line,
                    scene: scene.clone(),
                });
            }
        }
        if self.scene.as_ref().map(|s| &s.0) != scene.as_ref() {
            if let Some((n, from)) = self.scene.take() {
                self.walked.scenes.push((n, from, steps));
            }
            self.scene = scene.clone().map(|n| (n, steps));
        }
        let in_pp = scene.as_deref() == Some(PP_SCENE);
        let after_pp = self
            .walked
            .scene(PP_SCENE)
            .is_some_and(|(_, end)| steps <= end + PP_AFTER);
        if in_pp || after_pp {
            let h = self.run.placed(BROCK_NPC).0;
            if let Some(a) = self.run.world.actor(h).filter(|a| !a.removed) {
                self.walked
                    .brock
                    .push((steps, a.position.to_array(), in_pp));
            }
        }
        if let (Some(hp), Some(m)) = (self.run.health(), self.run.minion)
            && hp < 60.0
        {
            guacamole::scripts::set_health(&mut self.run.vm, m, 200);
            self.walked.topups.push((steps, hp));
        }
    }

    fn rest(&mut self, n: u32) {
        for _ in 0..n {
            self.step(Stick::new(0.0, 0.0), [false; 4]);
        }
    }

    /// The stick toward `to` across the ground at `push`, against the view
    /// the step before drew.
    fn toward(&self, to: [f32; 2], push: f32) -> Stick {
        let at = self.run.hero().pivot;
        let heading = (to[0] - at.x).atan2(to[1] - at.z).to_degrees();
        let d = (heading - self.run.bench.view).to_radians();
        Stick::new(-d.sin() * push, d.cos() * push)
    }

    fn in_scene(&self) -> bool {
        cutscene_name(&self.run).is_some() || guacamole::anchors::scene_holds(&self.run.vm)
    }

    /// Walked to within 1 m of `to`, his first attack every 7 steps while
    /// he's been held up half a second; false if 2400 steps don't get him
    /// there.
    fn walk(&mut self, to: [f32; 2]) -> bool {
        let (mut best, mut since) = (f32::MAX, 0u32);
        for k in 0..2400u32 {
            let at = self.run.hero().pivot;
            let d = (to[0] - at.x).hypot(to[1] - at.z);
            if d <= 1.0 {
                return true;
            }
            if d < best - 0.2 {
                (best, since) = (d, 0);
            } else {
                since += 1;
            }
            let stick = self.toward(to, 1.0);
            self.step(stick, [since > 30 && k % 7 == 0, false, false, false]);
        }
        false
    }

    /// A kid's push (openspec AS.219): the stick held toward `to` along the
    /// block's middle (a point [`KID_AIM`] past it the way `to` lies from
    /// it, as a hand steers a block straight rather than at a far point,
    /// which slid him round its corner while it waited between pushes) until
    /// `block` has moved `moves` times and come to rest (or gone, a block
    /// that lands in its pit taking itself off), then a half second more,
    /// as a hand holds it until the block goes and a moment past; at most
    /// 15 s. Each move's first step and where it rested go into the walk's
    /// pushes; false if it never moved.
    fn kid_push(&mut self, to: [f32; 2], block: &str, moves: usize) -> bool {
        let (h, _) = self.run.placed(block);
        let start = self.run.world.actor(h).map(|a| a.position).expect(block);
        let (dx, dz) = (to[0] - start.x, to[1] - start.z);
        let n = dx.hypot(dz).max(1e-3);
        let along = [dx / n * KID_AIM, dz / n * KID_AIM];
        let moving = |w: &Self| {
            w.run
                .vm
                .placement_of(h)
                .and_then(|i| w.run.vm.behaviour(i))
                .is_some_and(|b| ["2.", "3.", "4.", "5."].iter().any(|p| b.starts_with(p)))
        };
        let mut pushed = Pushed {
            block: block.to_owned(),
            moves: Vec::new(),
            off: false,
        };
        let (mut was, mut rested) = (false, None);
        let (ux, uz) = (dx / n, dz / n);
        for k in 0..900u32 {
            let b = self.run.world.actor(h).map_or(start, |a| a.position);
            // Off the block's back (beside it or past it), he comes back
            // behind its middle before he pushes again, as a hand lines a
            // block up (openspec AS.815: with his aim landing, an elf
            // lobber's arrow on 201 knocks him 2.5 m sideways between the
            // first block's two moves, and held at its far point he walked
            // up its side and on past it).
            let me = self.run.hero().pivot;
            let (px, pz) = (me.x - b.x, me.z - b.z);
            let (back, side) = (px * ux + pz * uz, px * uz - pz * ux);
            let aim = if back > -BLOCK_HALF {
                // Out to its side first, then round behind it.
                let s = if side < 0.0 { -1.0 } else { 1.0 };
                let out = BLOCK_HALF + 1.5;
                let back = if side.abs() < out - 0.5 {
                    back
                } else {
                    -BLOCK_HALF - 1.5
                };
                [
                    b.x + uz * s * out + ux * back,
                    b.z - ux * s * out + uz * back,
                ]
            } else if side.abs() > BLOCK_HALF {
                [b.x - ux * (BLOCK_HALF + 1.5), b.z - uz * (BLOCK_HALF + 1.5)]
            } else {
                [b.x + along[0], b.z + along[1]]
            };
            let stick = self.toward(aim, 1.0);
            self.step(stick, [false; 4]);
            let now = moving(self);
            let a = self.run.world.actor(h);
            let at = a.map_or([0.0; 3], |a| a.position.to_array());
            pushed.off = a.is_none_or(|a| a.removed);
            if now && !was {
                pushed.moves.push((self.run.steps, at));
            }
            if (was && !now) || pushed.off {
                if let Some(m) = pushed.moves.last_mut() {
                    m.1 = at;
                }
                if pushed.moves.len() >= moves {
                    rested = rested.or(Some(k));
                }
            }
            was = now;
            if rested.is_some_and(|r| k >= r + 30) {
                break;
            }
        }
        let moved = !pushed.moves.is_empty();
        println!("  push {pushed:?}, hero at {}", self.run.hero().pivot);
        self.walked.pushes.push(pushed);
        moved
    }

    /// The awake foes within `reach` m on his storey fought, nearest first,
    /// for at most `n` steps, until none has stood there for 4 s.
    fn fight(&mut self, reach: f32, n: u32) {
        let at = |w: &Self| {
            let p = w.run.hero().pivot;
            [p.x, p.z]
        };
        let mut trail = vec![at(self)];
        self.fight_for(reach, n, &mut trail);
        trail.push(at(self));
        self.walked.fights.push(trail);
    }

    fn fight_for(&mut self, reach: f32, n: u32, trail: &mut Vec<[f32; 2]>) {
        let (mut pressed, mut idle) = (0u32, 0u32);
        // Where a chase last got anywhere, and the side it steps to next
        // when it doesn't: a straight line at a foe across a wall holds him
        // still (the plateau's at (120.5, -143.3)).
        let (mut moved, mut side) = ((self.run.hero().pivot, 0u32), 1.0f32);
        for k in 0..n {
            let me = self.run.hero().pivot;
            if k % 15 == 0 {
                trail.push([me.x, me.z]);
            }
            let run = &self.run;
            let near = run
                .world
                .creatures()
                .into_iter()
                .chain(run.world.clones())
                .filter(|h| is_foe(&run.world.name(*h)))
                .filter(|h| {
                    run.vm
                        .placement_of(*h)
                        .is_some_and(|i| !run.vm.removed(i) && !run.vm.asleep(i))
                })
                .filter_map(|h| {
                    run.world
                        .actor(h)
                        .filter(|a| !a.removed)
                        .map(|a| a.position)
                })
                .filter(|p| (p.y - me.y).abs() < 6.0 && (p.x - me.x).hypot(p.z - me.z) < reach)
                .min_by(|a, b| a.distance(me).total_cmp(&b.distance(me)));
            let Some(near) = near else {
                idle += 1;
                if idle > 240 {
                    return;
                }
                self.rest(1);
                continue;
            };
            idle = 0;
            let far = (near.x - me.x).hypot(near.z - me.z);
            pressed = if far <= 2.5 { pressed + 1 } else { 0 };
            if pressed > 240 {
                // Pressed into him 4 s: stepped back out.
                let away = [me.x + (me.x - near.x) * 4.0, me.z + (me.z - near.z) * 4.0];
                for _ in 0..30 {
                    let stick = self.toward(away, 1.0);
                    self.step(stick, [false; 4]);
                }
                pressed = 0;
                continue;
            }
            if far <= 2.5 || me.distance(moved.0) > 0.5 {
                moved = (me, k);
            } else if k - moved.1 > 90 {
                // Chased 1.5 s without getting anywhere: stepped aside,
                // square to the line at him, a side at a time.
                let (dx, dz) = ((near.x - me.x) / far, (near.z - me.z) / far);
                let aside = [me.x - dz * side * 6.0, me.z + dx * side * 6.0];
                for _ in 0..45 {
                    let stick = self.toward(aside, 1.0);
                    self.step(stick, [false; 4]);
                }
                side = -side;
                moved = (self.run.hero().pivot, k);
                continue;
            }
            let stick = self.toward([near.x, near.z], if far > 2.5 { 1.0 } else { 0.35 });
            self.step(stick, [far <= 5.0 && k % 20 == 0, false, false, false]);
        }
    }

    /// One stretch's commands, as [`WAY`] spells them: false once a walk
    /// doesn't get there.
    fn stretch(&mut self, plan: &str) -> bool {
        for cmd in plan.split(';').map(str::trim).filter(|c| !c.is_empty()) {
            let w: Vec<&str> = cmd.split_whitespace().collect();
            let num = |i: usize| -> f32 { w[i].parse().expect(cmd) };
            match w[0] {
                "w" => {
                    if !self.walk([num(1), num(2)]) {
                        println!("!! {cmd}: stopped at {}", self.run.hero().pivot);
                        return false;
                    }
                }
                "h" | "push" => {
                    for _ in 0..num(3) as u32 {
                        let stick = self.toward([num(1), num(2)], 1.0);
                        self.step(stick, [false; 4]);
                    }
                }
                "k" => {
                    let moves = w.get(4).map_or(1, |n| n.parse().expect(cmd));
                    if !self.kid_push([num(1), num(2)], w[3], moves) {
                        println!("!! {cmd}: the block never moved");
                        return false;
                    }
                }
                "s" => self.rest(num(1) as u32),
                "t" => {
                    // A hand stops pressing once a scene starts: a door's
                    // key wakes Setup_002's life mage, whose intro △ skips.
                    for k in 0..num(1) as u32 * 10 {
                        if self.in_scene() {
                            break;
                        }
                        self.step(Stick::new(0.0, 0.0), [false, false, false, k % 10 == 0]);
                    }
                }
                "m" => {
                    for k in 0..num(1) as u32 {
                        self.step(Stick::new(0.0, 0.0), [false, false, false, k % 6 < 3]);
                    }
                }
                "a" => {
                    for k in 0..num(1) as u32 {
                        self.step(Stick::new(0.0, 0.0), [k % 7 == 0, false, false, false]);
                    }
                }
                "f" => self.fight(num(1), num(2) as u32),
                "cs" => {
                    for _ in 0..4000 {
                        if !self.in_scene() {
                            break;
                        }
                        self.rest(1);
                    }
                }
                other => panic!("{other}?"),
            }
        }
        true
    }
}

impl Walker {
    /// Level 201 from its landing, its intro skipped as a player skips it
    /// (△ every 20 steps past its second) until it hands him over: where
    /// [`WAY`] starts.
    fn on_the_way() -> Walker {
        let setup = Setup {
            interface: true,
            props: true,
            sounds: true,
            // The intro's flyover carries him off as the TV's does, so the
            // first island's four sleep and wake reading their hp (openspec
            // AS.630).
            posed_rigs: true,
            ..Setup::default()
        };
        let (run, _) = run_on_level(Mode::Play, LEVEL_201, setup);
        let watched = WATCHED.iter().map(|n| (*n, run.placed(n).0)).collect();
        let gates = spike_gates(&run);
        let sleepers = common::sleepers::Sleepers::of(&run);
        let mut w = Walker {
            run,
            gates,
            walked: Walked {
                sleepers,
                ..Walked::default()
            },
            watched,
            last: HashMap::new(),
            card: None,
            scene: None,
        };
        w.rest(2);
        w.run.join().unwrap_or_else(|h| panic!("{h}"));
        for k in 0..3000u32 {
            w.step(
                Stick::new(0.0, 0.0),
                [false, false, false, k > 120 && k % 20 == 10],
            );
            if k > 300 && !w.in_scene() {
                break;
            }
        }
        w.rest(60);
        println!("handed over at step {} {}", w.run.steps, w.run.hero().pivot);
        w
    }
}

/// The walk, once for every test.
fn walked() -> &'static Walked {
    static WALKED: OnceLock<Walked> = OnceLock::new();
    WALKED.get_or_init(|| {
        let started = std::time::Instant::now();
        println!("load at start: {}", load());
        let mut w = Walker::on_the_way();
        for (name, plan) in WAY {
            w.walked.low = None;
            let ok = w.stretch(plan);
            println!(
                "{name}: {} at step {} {} health {:?}, {} top-ups so far",
                if ok { "done" } else { "STOPPED" },
                w.run.steps,
                w.run.hero().pivot,
                w.run.health(),
                w.walked.topups.len()
            );
            w.walked.stretches.push((name, w.run.steps, ok));
            let low = w.walked.low.unwrap_or(w.run.hero().pivot.y);
            w.walked.lowest.push((name, low));
            let off = PIT_PADS.map(|p| {
                let h = w.run.placed(p).0;
                w.run.world.actor(h).is_none_or(|a| a.removed)
            });
            w.walked.pads.push((name, off));
            if !ok {
                break;
            }
        }
        w.rest(1);
        let mut walked = w.walked;
        walked.level_change = w.run.world.level_change().map(|c| c.name.clone());
        walked.steps = w.run.steps;
        walked.seconds = started.elapsed().as_secs_f64();
        println!(
            "{} steps in {:.1} s, {} top-ups, {} stops, level change {:?}; load at end: {}",
            walked.steps,
            walked.seconds,
            walked.topups.len(),
            walked.stops.len(),
            walked.level_change,
            load()
        );
        for (n, a, b) in &walked.scenes {
            println!("  scene {n} {a}-{b}");
        }
        for (k, f) in walked.fights.iter().enumerate() {
            let way: Vec<String> = f
                .iter()
                .map(|p| format!("{:.1} {:.1}", p[0], p[1]))
                .collect();
            println!("  fight {k}: {}", way.join("; "));
        }
        for c in &walked.cards {
            println!(
                "  card {:?} {}-{} ({:.2} s) in {:?}",
                c.string,
                c.from,
                c.to,
                c.seconds(),
                c.scene
            );
        }
        for s in &walked.states {
            println!(
                "  {} {} {} awake {} range {}",
                s.step, s.name, s.behaviour, s.awake, s.range
            );
        }
        walked
    })
}

/// AU.53: every stretch of the way walked on the stick, nothing stopped in
/// play, and the arena's outro asking for the hub's first stage; the
/// top-ups counted.
#[test]
#[ignore = "reads the Giants dump"]
fn level_201_is_walked_from_its_landing_to_the_hub() {
    let w = walked();
    assert_eq!(w.stretches.len(), WAY.len(), "{:#?}", w.stretches);
    assert!(w.stretches.iter().all(|s| s.2), "{:#?}", w.stretches);
    assert!(w.stops.is_empty(), "{:#?}", w.stops);
    assert_eq!(w.level_change.as_deref(), Some("level_hub_2_stage_1"));
    println!("{} top-ups: {:?}", w.topups.len(), w.topups);
}

/// Openspec AS.3566: walked away and back. The walk leaves what it opened
/// and comes back past it (the house rooms and back out, the channel walked
/// back to the second house and the fourth door): every scripted placement
/// but a creature that a kid changed on its first wake and woke again since
/// comes back changed, none shut, armed or ready to talk again, and the way
/// on stays open (the walk reaches the hub). The doors behind the key locks
/// come back done, the opened spike gates down or gone. Two scripts settle
/// again by their own design and are read so: a house's door opens as he
/// nears and shuts behind him, and an eye-timer door shuts on its own
/// timer, its eye there to be hit again.
#[test]
#[ignore = "reads the Giants dump"]
fn what_he_left_comes_back_as_he_left_it() {
    let w = walked();
    w.sleepers.print("level 201's walk");
    let returns = w.sleepers.returns();
    assert!(
        !returns.is_empty(),
        "the walk woke nothing it changed again"
    );
    const BY_DESIGN: [&str; 3] = [
        "Generic_House_door_Script.ai",
        "GameElement_DoorTimer.ai",
        "GameElement_DoorTimer_EyeballTrigger.ai",
    ];
    let again: Vec<String> = w
        .sleepers
        .came_back_as_they_began()
        .iter()
        .filter(|p| !BY_DESIGN.iter().any(|d| p.script.ends_with(d)))
        .map(|p| p.line())
        .collect();
    assert!(again.is_empty(), "{again:#?}");
    assert_eq!(w.level_change.as_deref(), Some("level_hub_2_stage_1"));
}

/// Openspec AS.447: each fight gate the way opens takes its blocked-by-combat
/// mark off with it: the gate sets the mark's `kill` as its spikes start
/// down, the mark fades over 0.3 s and goes, within 30 steps.
#[test]
#[ignore = "reads the Giants dump"]
fn each_fight_gate_takes_its_mark_off_as_it_opens() {
    let w = walked();
    for (gate, lowered, _, gone) in &w.marks {
        println!("{gate}: spikes down from step {lowered}, its mark gone at {gone:?}");
    }
    let gates: std::collections::BTreeSet<&str> = w.marks.iter().map(|m| m.0.as_str()).collect();
    assert!(gates.len() >= 4, "the way's fight gates: {gates:?}");
    for (gate, lowered, _, gone) in &w.marks {
        assert!(
            gone.is_some_and(|g| g >= *lowered && g - lowered <= 30),
            "{gate}: lowered at {lowered}, its mark gone at {gone:?}"
        );
    }
}

/// AU.53: each setup's controller, woken by its own trigger, runs its
/// fights and takes itself off, in the way's order.
#[test]
#[ignore = "reads the Giants dump"]
fn its_setups_end_by_their_own_fights_in_order() {
    let w = walked();
    let setups = [
        "Setup_001_Controller",
        "Setup_002_Controller",
        "Setup_003_Controller",
        "Setup_003B_Controller",
        "Setup_004_Controller",
        "Setup_005_Controller",
    ];
    let ends: Vec<(&str, Option<u32>)> = setups.iter().map(|n| (*n, w.removed(n))).collect();
    assert!(ends.iter().all(|e| e.1.is_some()), "{ends:?}");
    assert!(ends.windows(2).all(|p| p[0].1 < p[1].1), "{ends:?}");
    for n in setups {
        let woke = w.of(n).iter().filter(|s| s.awake).count();
        assert!(woke > 0, "{n} never woke: {:?}", w.of(n));
    }
}

/// AS.160's half on level 201: the life wall's first trigger, past the
/// second setup, takes the landing's people off and wakes the wall's
/// controller for the life area; the second, at the cave's mouth, puts it
/// to sleep while he's in its box and back after.
#[test]
#[ignore = "reads the Giants dump"]
fn its_life_wall_follows_its_two_triggers() {
    let w = walked();
    let flynn = w.removed("Flynn").expect("the landing's Flynn taken off");
    let ranges: Vec<(u32, f32)> = w
        .of("ElementalWallController_life")
        .iter()
        .map(|s| (s.step, s.range))
        .collect();
    println!("Flynn off at {flynn}; the wall's ranges {ranges:?}");
    assert!(
        ranges.iter().any(|&(_, r)| r == 0.0),
        "asleep in the cave's box: {ranges:?}"
    );
    let first_zero = ranges.iter().find(|r| r.1 == 0.0).unwrap().0;
    assert!(
        ranges.iter().any(|&(at, r)| at > first_zero && r == 200.0),
        "awake again after: {ranges:?}"
    );
}

/// AS.630: from 201's start, its intro skipped as a kid skips it, every
/// creature its first three fights meet holds its hp and is beaten: the
/// first island's two Chompies and two ghost lobbers set up on the load's
/// first step, before the enemy system has filled the stats they read, and
/// hold 0, which no hit takes down; the intro's flyover carries him off,
/// they sleep, and wake reading theirs (the TV's way: the rigs posed). Each
/// fight's creatures within 40 m are read at its start, and every one met
/// must be gone by the third's end (the first fight sees the island's two
/// on their ledge).
#[test]
#[ignore = "reads the Giants dump"]
fn level_201s_first_three_fights_can_be_beaten() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut w = fresh();
    let fights = [
        "w 157 -168; w 156 -171; w 144 -170; f 40 3000",
        "w 135.1 -166.5; w 130 -168; f 40 2000",
        "w 130.3 -167.8; w 124 -150; f 40 2000",
    ];
    let mut met = Vec::new();
    for (k, plan) in fights.iter().enumerate() {
        let (walk, fight) = plan.rsplit_once(';').unwrap();
        assert!(w.stretch(walk), "fight {k}: the walk to it");
        let me = w.run.hero().pivot;
        let run = &w.run;
        let here: Vec<(String, Handle, Option<i32>)> = run
            .world
            .creatures()
            .into_iter()
            .filter(|h| is_foe(&run.world.name(*h)))
            .filter_map(|h| {
                let id = run.vm.placement_of(h)?;
                let a = run.world.actor(h)?;
                let near = (a.position.y - me.y).abs() < 6.0
                    && (a.position.x - me.x).hypot(a.position.z - me.z) < 40.0;
                (near && !a.removed && !run.vm.removed(id) && !run.vm.asleep(id)).then(|| {
                    (
                        run.world.name(h),
                        h,
                        guacamole::scripts::health(&run.vm, id),
                    )
                })
            })
            .collect();
        println!("fight {k} at step {}: {here:?}", w.run.steps);
        for (name, h, hp) in here {
            if met.iter().all(|(m, _, _)| *m != name) {
                assert!(
                    hp.is_some_and(|hp| hp > 0),
                    "fight {k}: {name} holds hp {hp:?}"
                );
                met.push((name, h, k));
            }
        }
        assert!(w.stretch(fight), "fight {k}");
    }
    for (name, h, k) in &met {
        let gone = w.run.world.actor(*h).is_none_or(|a| a.removed);
        assert!(
            gone,
            "{name} (met at fight {k}) still up at step {}",
            w.run.steps
        );
    }
    let met: Vec<&String> = met.iter().map(|(n, _, _)| n).collect();
    println!(
        "beaten {} creatures: {met:?}; {} steps, {:.1} s, load {}",
        met.len(),
        w.run.steps,
        started.elapsed().as_secs_f64(),
        load()
    );
    for name in ["Enemy_Chompy(1)", "Enemy_Chompy(2)"] {
        assert!(met.iter().any(|m| *m == name), "{name} never met");
    }
}

/// AS.136's half on level 201: its four enemy intros each put up their
/// enemy's card in their own scene for their scripts' time, a line of its
/// own each; by name and timing only.
#[test]
#[ignore = "reads the Giants dump"]
fn its_enemy_intros_put_up_their_cards() {
    let w = walked();
    let want = [
        ("S2_Enemy_Chompy_Name", "IGC_Green_Chompy_Reveal", 3.0),
        ("Elf_Armored_Near", "IGC_Armored_Elf_Near", 2.2),
        ("S2_Enemy_LifeMage_Name", "IGC_Life_Mage", 2.5),
        ("S2_Enemy_ElfHeavy_Name", "IGC_Elf_Heavy_Reveal", 2.5),
    ];
    let got: Vec<(Option<&str>, Option<&str>, f32)> = w
        .cards
        .iter()
        .map(|c| (c.string.as_deref(), c.scene.as_deref(), c.seconds()))
        .collect();
    assert_eq!(got.len(), want.len(), "{got:?}");
    for ((string, scene, secs), (n, s, d)) in got.iter().zip(want) {
        assert_eq!((*string, *scene), (Some(n), Some(s)), "{got:?}");
        assert!((secs - d).abs() < 0.1, "{n}: {secs} s against {d}");
    }
    let mut lines: Vec<u64> = w.cards.iter().map(|c| c.line).collect();
    lines.sort_unstable();
    lines.dedup();
    assert_eq!(lines.len(), want.len(), "a line each");
}

/// AU.53: the arena's battle as its castle script runs it, the commander
/// staying to command the waves: the half battle's scene, Brock's, the heavy
/// elf's reveal and his fight, the outro, the script taking itself off and
/// the level change after.
#[test]
#[ignore = "reads the Giants dump"]
fn its_arena_runs_its_battle_to_the_outro() {
    let w = walked();
    let scenes = [
        "IGC_Arena_HalfBattle",
        "IGC_Arena_BrockBattle",
        "IGC_Elf_Heavy_Reveal",
        "IGC_Arena_Outro",
    ];
    let at: Vec<(&str, Option<(u32, u32)>)> = scenes.iter().map(|n| (*n, w.scene(n))).collect();
    assert!(at.iter().all(|a| a.1.is_some()), "{at:?}");
    assert!(at.windows(2).all(|p| p[0].1 < p[1].1), "{at:?}");
    let castle: Vec<&str> = w
        .of("castleArena_script")
        .iter()
        .map(|s| s.behaviour.as_str())
        .collect();
    for b in ["start battle", "waiting", "end", "removed"] {
        assert!(castle.contains(&b), "{b}: {castle:?}");
    }
    let outro = at[3].1.unwrap();
    assert!(
        w.removed("castleArena_script")
            .is_some_and(|s| s >= outro.0),
        "{castle:?}"
    );
}

/// AS.171: the heavy elf's reveal looks at him. It looks from its
/// placement's own waypoints, and its placement is a template the arena's
/// script clones: a clone read none, so its eye went to the world's
/// origin and slid off down -z (chotchki's playtest of 2026-11-22, "the
/// camera pulled away to a completely random part of the level"). Every
/// step its eye stays within 45 m of the arena's middle (its first steps the
/// game camera's, 32 m off), and by its end he
/// stands within 25 m of the eye and 30° of the way it looks.
#[test]
#[ignore = "reads the Giants dump"]
fn its_heavy_elfs_reveal_looks_at_him() {
    let w = walked();
    let reveal = &w.reveal;
    assert!(
        reveal.len() > 60,
        "the reveal played: {} steps",
        reveal.len()
    );
    let arena = bevy::math::Vec3::from_array(ARENA);
    for RevealStep { step, eye, .. } in reveal {
        let off = bevy::math::Vec3::from_array(*eye).distance(arena);
        assert!(
            off < 45.0,
            "step {step}: the eye {eye:?} {off:.1} m off the arena"
        );
    }
    let RevealStep {
        step,
        eye,
        look,
        elf,
    } = reveal.last().unwrap();
    let elf = bevy::math::Vec3::from_array(elf.expect("the heavy elf stands"));
    let to = elf - bevy::math::Vec3::from_array(*eye);
    let off = to
        .angle_between(bevy::math::Vec3::from_array(*look))
        .to_degrees();
    println!(
        "the reveal's last step {step}: the eye {eye:?}, him {:.1} m off at {off:.1} degrees",
        to.length()
    );
    assert!(
        to.length() < 25.0 && off < 30.0,
        "{:.1} m, {off:.1} degrees",
        to.length()
    );
}

/// AS.187: the practice pit's last scene jumps Brock off the yard to the
/// landing below on its own arc: he rises well over the yard (the jump's
/// 25 ft reach) and comes down on the ground by his landing, his way's
/// second waypoint, which stands 1.2 m over the ground 3.4 m under the
/// yard (where his walk carried him flat and 6.6 m short before), never
/// under the ground; walked on to its third, he jumps again for its
/// fourth, up off the ground there as the scene ends and takes him off.
#[test]
#[ignore = "reads the Giants dump"]
fn its_practice_pit_scene_jumps_brock_to_his_landing() {
    let w = walked();
    assert!(w.scene(PP_SCENE).is_some(), "{:?}", w.scenes);
    let way = waypoints(BROCK_WAY);
    let grounds: Vec<f32> = way.iter().map(|p| ground_under(*p)).collect();
    let (yard, landing) = (way[0], way[1]);
    println!("Brock's way {way:?}, the ground under it {grounds:?}");
    for b in w.brock.iter().step_by(15) {
        println!("  {} {:?} {}", b.0, b.1, b.2);
    }
    let ys: Vec<f32> = w.brock.iter().map(|b| b.1[1]).collect();
    // The first jump: off the yard, its arc within 2 s (120 steps).
    let off = ys
        .iter()
        .position(|y| *y > yard[1] + 0.5)
        .expect("off the yard");
    let arc = off..(off + 120).min(ys.len());
    let peak = arc.fold(off, |best, k| if ys[k] > ys[best] { k } else { best });
    println!(
        "top {:.2} at step {} over the yard's {:.2}",
        ys[peak], w.brock[peak].0, yard[1]
    );
    assert!(
        ys[peak] > yard[1] + 3.0,
        "rose: {} over {}",
        ys[peak],
        yard[1]
    );
    let down = w.brock[peak..]
        .iter()
        .position(|b| (b.1[1] - grounds[1]).abs() < 0.15)
        .map(|k| peak + k)
        .unwrap_or_else(|| panic!("never down by {landing:?}: {:?}", w.brock.last()));
    let at = w.brock[down].1;
    let off = (at[0] - landing[0]).hypot(at[2] - landing[2]);
    println!(
        "down at step {}: {at:?}, {off:.2} m from his landing",
        w.brock[down].0
    );
    assert!(off < 2.0, "by his landing: {at:?} against {landing:?}");
    let lowest = grounds.iter().copied().fold(f32::MAX, f32::min);
    assert!(
        ys.iter().all(|y| *y > lowest - 0.3),
        "never under the ground: {:?}",
        ys.iter().copied().fold(f32::MAX, f32::min)
    );
    let again = ys[down..].iter().copied().fold(f32::MIN, f32::max);
    assert!(again > grounds[2] + 3.0, "the second jump rose: {again}");
}

/// The ground under `at` on level 201, metres: what its collision meets
/// on a ray down from 3 m over it.
fn ground_under(at: [f32; 3]) -> f32 {
    use guac_motion::seam::Vec3;
    let usr = dump().join("PS3_GAME/USRDIR");
    let bytes = guac_extract::scripts::entry(&usr, &format!("level/{LEVEL_201}.bld")).unwrap();
    let igz = guac_formats::igz::Igz::parse(&bytes).unwrap();
    let (bodies, _) = level_bodies(&igz, LEVEL_201);
    let world = guac_motion::parry::ParryWorld::new(&bodies).unwrap();
    let at = Vec3::from_array(at);
    guac_motion::ground::ray(&world, at + Vec3::Y * 3.0, Vec3::NEG_Y, 10.0, &[])
        .expect("ground")
        .point
        .y
}

/// The waypoints of level 201's placement `name`, metres, off its file.
fn waypoints(name: &str) -> Vec<[f32; 3]> {
    let usr = dump().join("PS3_GAME/USRDIR");
    let bytes = guac_extract::scripts::entry(&usr, &format!("level/{LEVEL_201}.bld")).unwrap();
    let igz = guac_formats::igz::Igz::parse(&bytes).unwrap();
    let p = guac_formats::level::Placements::read(&igz).unwrap();
    let actor = p
        .actors
        .iter()
        .find(|a| a.name() == Some(name))
        .unwrap_or_else(|| panic!("no {name}"));
    p.waypoints(actor)
        .iter()
        .map(|w| w.init_matrix.position)
        .collect()
}

/// A fresh run on level 201 with Eruptor joined and its intro skipped, as
/// [`walked`] starts, for a test of its own.
fn fresh() -> Walker {
    fresh_as(None)
}

/// [`fresh`] with `character` joined in Eruptor's place.
fn fresh_as(character: Option<Character>) -> Walker {
    let setup = Setup {
        interface: true,
        props: true,
        sounds: true,
        character,
        posed_rigs: true,
        // GUAC_TEST_WAKE=every runs the suite on the original's wake rule
        // (openspec AS.246, AS.268).
        wake: match std::env::var("GUAC_TEST_WAKE").as_deref() {
            Ok("every") => Wake::Every,
            Ok("kept") => Wake::Kept,
            Ok("listed") => Wake::Listed,
            _ => Wake::Tv,
        },
        ..Setup::default()
    };
    let (run, _) = run_on_level(Mode::Play, LEVEL_201, setup);
    let gates = spike_gates(&run);
    let mut w = Walker {
        run,
        gates,
        walked: Walked::default(),
        watched: Vec::new(),
        last: HashMap::new(),
        card: None,
        scene: None,
    };
    w.rest(2);
    w.run.join().unwrap_or_else(|h| panic!("{h}"));
    for k in 0..3000u32 {
        w.step(
            Stick::new(0.0, 0.0),
            [false, false, false, k > 120 && k % 20 == 10],
        );
        if k > 300 && !w.in_scene() {
            break;
        }
    }
    w.rest(60);
    w
}

/// AU.53's review: two pits a walk drops into off level 201's way, whose
/// one way out is the jump pad in each (a walk out of either is a step past
/// any the hero climbs), the pads on the TV's listing
/// (`level_201::PASSAGE`). The one below the landing's yard: set down on
/// the yard's edge, he walks off it into the pit, then onto its pad with the
/// stick held back toward the yard and lands up there again; off the
/// listing the pit kept him. The one off the grass the bridge drops him on:
/// its pad, which the level's controller takes off at its start, is back
/// from the bridge's fall to Setup_005's end (the walk's record).
#[test]
#[ignore = "reads the Giants dump"]
fn its_pits_jump_pads_take_him_back_up() {
    let (pad, edge, height) = ("PvP_JumpPad_NORMAL(2)", [109.8, -123.8], 16.5);
    let mut w = fresh();
    let (h, at) = w.run.placed(pad);
    w.run
        .put(guac_motion::seam::Vec3::new(edge[0], height, edge[1]), 0.0);
    w.rest(30);
    // Off the edge toward the pad.
    let mut low = f32::MAX;
    for _ in 0..300 {
        let stick = w.toward([at.x, at.z], 1.0);
        w.step(stick, [false; 4]);
        low = low.min(w.run.hero().pivot.y);
    }
    let fell = w.run.hero().pivot;
    let on = w.run.world.actor(h).map(|a| (a.active, a.removed));
    // Onto the pad (he stands by it now) and on toward the yard.
    let mut top = fell.y;
    for _ in 0..600 {
        let stick = w.toward(edge, 1.0);
        w.step(stick, [false; 4]);
        top = top.max(w.run.hero().pivot.y);
    }
    w.rest(60);
    let end = w.run.hero().pivot;
    println!(
        "{pad}: from the yard at {height} down to {low:.2} ({fell}), the pad (awake, off) {on:?}, up to {top:.2}, at the end {end} ({} stops)",
        w.walked.stops.len()
    );
    assert!(w.walked.stops.is_empty(), "{:#?}", w.walked.stops);
    assert!(low < height - 5.0, "into the pit: {low}");
    assert!(end.y > height - 1.5, "back up in the yard: {end}");
    // On the walk: the yard's pad on while he's about the landing, the
    // grass pit's on from the bridge's fall to Setup_005's end (the level's
    // controller takes it off at its start, the bridge's scene puts it back).
    let walked = walked();
    println!("the pads off after each stretch: {:?}", walked.pads);
    let off = |stretch: &str| {
        walked
            .pads
            .iter()
            .find(|(n, _)| n.starts_with(stretch))
            .map(|p| p.1)
    };
    assert_eq!(
        off("the landing").map(|o| o[0]),
        Some(false),
        "{:?}",
        walked.pads
    );
    for stretch in ["Setup_004", "the channel", "the second door"] {
        assert_eq!(off(stretch).map(|o| o[1]), Some(false), "{stretch}");
    }
}

/// openspec AS.175 with AS.168: the life area's first vine bridge. Set down
/// on its pan's trigger past the life wall (a Life hero's way in, the Mac's
/// run walks it), the pan opens the activator, whose roots burst and whose
/// platform grows with no solid, then lays its completed platform, which
/// stands for actors by its own solid, stretched across the gap; the hero
/// walks off the activator's end along it and over to the far side, where
/// before the bridge's own clones ran he fell.
#[test]
#[ignore = "reads the Giants dump"]
fn the_life_areas_first_vine_bridge_carries_him_over() {
    use guac_motion::seam::Vec3;
    let mut w = fresh();
    let (_, pan) = w.run.placed("Pan_Activate");
    let (act, at) = w.run.placed("Activator_Template(1)");
    w.run.put(pan + Vec3::new(0.0, 1.0, 0.0), 0.0);
    let start = w.run.steps;
    let done = |w: &Walker| {
        w.run
            .vm
            .placement_of(act)
            .and_then(|id| w.run.vm.behaviour(id))
            .is_some_and(|b| b.starts_with("5"))
    };
    while !done(&w) {
        assert!(
            w.run.steps < start + 2400,
            "the activator in {:?}",
            w.run
                .vm
                .placement_of(act)
                .and_then(|id| w.run.vm.behaviour(id))
        );
        w.rest(1);
    }
    w.rest(120);
    let bridge: Vec<(
        Handle,
        guac_motion::solid::HavokSolid,
        guac_motion::seam::Pose,
    )> = w
        .run
        .world
        .creature_bodies()
        .into_iter()
        .filter(|(h, _, _)| {
            w.run
                .world
                .actor(*h)
                .and_then(|a| a.template)
                .and_then(|t| w.run.world.template(t))
                .is_some_and(|p| p.name == "NatureBridgePlatformCompleted")
        })
        .collect();
    println!(
        "grown {} steps on: {:?}",
        w.run.steps - start,
        bridge
            .iter()
            .map(|b| (b.2.position, b.1))
            .collect::<Vec<_>>()
    );
    let [(h, _, _)] = bridge[..] else {
        panic!("the completed platform stands: {bridge:?}");
    };
    let a = w.run.world.actor(h).unwrap();
    println!(
        "the activator at {at}, the platform at {} facing {} scale {:?} solid {:?}",
        a.position, a.angles.facing, a.scale, a.solid
    );
    // Off the activator's end, north along the platform, to the far side.
    const FAR: [f32; 2] = [70.9, -81.5];
    w.run.put(at + Vec3::new(0.0, 0.5, 0.0), 0.0);
    w.rest(30);
    let mut low = f32::MAX;
    for _ in 0..900 {
        let me = w.run.hero().pivot;
        if (me.x - FAR[0]).hypot(me.z - FAR[1]) < 1.0 {
            break;
        }
        let stick = w.toward(FAR, 1.0);
        w.step(stick, [false; 4]);
        low = low.min(w.run.hero().pivot.y);
    }
    let end = w.run.hero().pivot;
    println!("over to {end}, lowest {low:.2}");
    assert!(
        (end.x - FAR[0]).hypot(end.z - FAR[1]) < 1.5,
        "never got over: {end}"
    );
    assert!(low > at.y - 2.0, "fell off it: {low}");
    assert!(w.walked.stops.is_empty(), "{:#?}", w.walked.stops);
}

/// A life area bridge's leg: its pan and where he's set down on it, the
/// activator it opens, where its bridge's walk starts and the far side.
type Leg = (&'static str, [f32; 3], &'static str, [f32; 2], [f32; 2]);

/// openspec AS.183: the life area past its island's ambush. Its battle's
/// end is set as it leaves it (the initializer taken off: the TV doesn't
/// run the battle, AS.200); then each later bridge from its pan, as the
/// first: the fight's pan opens the second activator, the second pan (on
/// the west island) the third, the third (north of the ambush's arena) the
/// fourth; each lays its completed platform, which stands for actors by
/// its own solid across its gap, and he walks over it, never falling. Then
/// the area's way out: walked onto its teleporter's start (west, by the hat
/// box), he's carried back to its end by the first bridge (the helper
/// `Teleporter_Helper.ai` its start makes, on 201's listing since AS.183;
/// off it he stood on the start).
#[test]
#[ignore = "reads the Giants dump"]
fn the_life_areas_later_bridges_and_its_teleporter_carry_him() {
    use guac_motion::seam::Vec3;
    let mut w = fresh();
    let (init, _) = w.run.placed("Phase Director Initializer 201 Minion");
    assert!(w.run.vm.remove(init));
    let obj = *w
        .run
        .handles
        .iter()
        .find(|(_, h)| **h == init)
        .expect("its object")
        .0;
    assert!(w.run.world.take_off(obj));
    let platforms = |w: &Walker| -> Vec<Vec3> {
        w.run
            .world
            .creature_bodies()
            .into_iter()
            .filter(|(h, _, _)| {
                w.run
                    .world
                    .actor(*h)
                    .and_then(|a| a.template)
                    .and_then(|t| w.run.world.template(t))
                    .is_some_and(|p| p.name == "NatureBridgePlatformCompleted")
            })
            .map(|(_, _, pose)| pose.position)
            .collect()
    };
    let legs: [Leg; 3] = [
        (
            "Pan_Activate(1)",
            [58.68, 30.0, -57.63],
            "Activator_Template(2)",
            [55.4, -57.3],
            [33.6, -57.2],
        ),
        (
            "Pan_Activate(2)",
            [26.32, 33.6, -43.48],
            "Activator_Template(3)",
            [27.5, -43.0],
            [54.4, -43.3],
        ),
        (
            "Pan_Activate(3)",
            [68.76, 30.0, -22.02],
            "Activator_Template(4)",
            [64.8, -21.96],
            [49.3, -21.1],
        ),
    ];
    for (k, (pan, at, act, foot, far)) in legs.into_iter().enumerate() {
        w.run.put(Vec3::from_array(at), 270.0);
        let act = w.run.placed(act).0;
        let start = w.run.steps;
        let done = |w: &Walker| {
            w.run
                .vm
                .placement_of(act)
                .and_then(|id| w.run.vm.behaviour(id))
                .is_some_and(|b| b.starts_with("5"))
        };
        while !done(&w) {
            assert!(w.run.steps < start + 1500, "{pan}'s bridge never grew");
            w.rest(1);
        }
        let grown = w.run.steps - start;
        w.rest(120);
        let laid = platforms(&w);
        assert_eq!(laid.len(), k + 1, "{pan}: each bridge laid: {laid:?}");
        let mut low = f32::MAX;
        for (to, n) in [(foot, 400u32), (far, 900)] {
            for _ in 0..n {
                let me = w.run.hero().pivot;
                if (me.x - to[0]).hypot(me.z - to[1]) < 0.8 {
                    break;
                }
                let s = w.toward(to, 1.0);
                w.step(s, [false; 4]);
                low = low.min(w.run.hero().pivot.y);
            }
        }
        let end = w.run.hero().pivot;
        println!(
            "{pan}: grown {grown} steps on, its platform at {}, over to {end}, lowest {low:.2}",
            laid[k]
        );
        assert!(
            (end.x - far[0]).hypot(end.z - far[1]) < 1.5,
            "{pan}: never got over: {end}"
        );
        assert!(low > at[1] - 2.0, "{pan}: fell off it: {low}");
    }
    // The way out: onto the teleporter's start, back to its end.
    let (_, start_at) = w.run.placed("TeleporterStart(1)");
    let (_, end_at) = w.run.placed("TeleporterEnd(1)");
    w.run.put(start_at + Vec3::new(0.0, 1.0, 3.0), 0.0);
    w.rest(30);
    let mut taken = None;
    for _ in 0..600 {
        let s = w.toward([start_at.x, start_at.z], 1.0);
        w.step(s, [false; 4]);
        if w.run.hero().pivot.distance(start_at) > 30.0 {
            taken = Some(w.run.steps);
            break;
        }
    }
    w.rest(120);
    let end = w.run.hero().pivot;
    println!("the teleporter: taken at {taken:?}, him at {end}, its end at {end_at}");
    assert!(
        taken.is_some(),
        "the teleporter left him on its start: {end}"
    );
    assert!(
        (end.x - end_at.x).hypot(end.z - end_at.z) < 1.5,
        "by its end: {end}"
    );
    assert!(w.walked.stops.is_empty(), "{:#?}", w.walked.stops);
}

/// Whether `h` runs an enemy action queue now (`EnemySystem_ActionQueues`,
/// one past its start): a queue that runs takes no new start, so the
/// avoider's hold, queued then, lets it run on (openspec AS.190).
fn queue_runs(w: &Walker, h: Handle) -> bool {
    let vm = &w.run.vm;
    vm.program()
        .global_named("EnemySystem_ActionQueues")
        .and_then(|g| vm.global_peek(g))
        .and_then(|s| vm.set(s).map(<[_]>::to_vec))
        .unwrap_or_default()
        .iter()
        .any(|q| {
            vm.field(*q, "^enemy").map(|e| vm.value(e)) == Some(guac_script::Value::Entity(h))
                && vm
                    .field(*q, "executionphase")
                    .and_then(|v| vm.value(v).as_i32())
                    .is_some_and(|p| p > 0)
        })
}

/// openspec AS.177, AS.190: the arena's lemming avoider. In the arena once
/// its battle's first wave is up and its Chompies have ended their entry
/// (each one's action queue, the leap into the arena, done: while one runs
/// the avoider's queue takes no start), the hero dropped off the arena's
/// floor beyond its rim: while he's below it the avoider queues each its
/// clip and idle and holds them, so they slide out of what they were doing
/// and stand; off the listing they run on at him to the rim. None follows him off; the
/// minion's own fall check brings him back up, and the wave comes on again.
#[test]
#[ignore = "reads the Giants dump"]
fn its_arenas_wave_stays_on_the_floor_with_him_below_it() {
    use guac_motion::seam::Vec3;
    const CENTRE: [f32; 3] = [-198.16, 24.05, 76.91];
    let mut w = fresh();
    // Past the fifth gate, the walk's own way through the eyeballs and into
    // the arena's intro.
    w.run.put(Vec3::new(-175.8, 26.0, 22.2), 0.0);
    w.rest(30);
    assert!(w.stretch(
        "h -180.3 20.7 20; a 150; s 30; w -173.2 22.2; w -171.2 24.2; w -168.2 25.2; w -165.2 26.2; w -162.8 27.8; w -162.8 31.8; w -160.2 32.2; h -158.6 34.3 20; a 150; w -162.8 30.2; w -163.2 26.8; w -166.8 26.2; w -168.2 28.8; w -172.2 28.8; w -175.8 29.2; w -175.8 33.2; w -175.8 37.2; w -175.8 41.2; s 120; cs; s 200"
    ));
    let wave = |w: &Walker| -> Vec<(Handle, Vec3)> {
        let run = &w.run;
        run.world
            .creatures()
            .into_iter()
            .chain(run.world.clones())
            .filter(|h| is_foe(&run.world.name(*h)))
            .filter(|h| {
                run.vm
                    .placement_of(*h)
                    .is_some_and(|i| !run.vm.removed(i) && !run.vm.asleep(i))
            })
            .filter_map(|h| {
                run.world
                    .actor(h)
                    .filter(|a| !a.removed)
                    .map(|a| (h, a.position))
            })
            .filter(|(_, p)| (p.x - CENTRE[0]).hypot(p.z - CENTRE[2]) < 40.0)
            .collect()
    };
    let start = w.run.steps;
    while wave(&w).len() < 2 || w.in_scene() {
        assert!(w.run.steps < start + 6000, "no wave: {:?}", wave(&w));
        w.rest(1);
    }
    w.rest(60);
    let chompies = |w: &Walker| -> Vec<Handle> {
        let mut c: Vec<Handle> = wave(w)
            .into_iter()
            .map(|(h, _)| h)
            .filter(|h| w.run.world.name(*h).contains("Chompy"))
            .collect();
        c.sort_unstable();
        c.dedup();
        c
    };
    let entering = w.run.steps;
    while chompies(&w).iter().any(|h| queue_runs(&w, *h)) {
        assert!(
            w.run.steps < entering + 1800,
            "the Chompies' entry never ended"
        );
        w.rest(1);
    }
    let up: Vec<(Handle, Vec3)> = chompies(&w)
        .into_iter()
        .filter_map(|h| w.run.world.actor(h).map(|a| (h, a.position)))
        .collect();
    println!(
        "the wave {} steps on, its Chompies' entries over {} steps after: {up:?}",
        w.run.steps - start,
        w.run.steps - entering
    );
    let (avoider, _) = w.run.placed("Enemy_LemmingAvoider");
    let holding = |w: &Walker| {
        let id = w.run.vm.placement_of(avoider)?;
        let set = w.run.vm.local(id, "held enemies")?;
        w.run.vm.set(set).map(<[_]>::len)
    };
    println!(
        "the avoider awake {:?}, holding {:?}",
        w.run.world.actor(avoider).map(|a| a.active),
        holding(&w)
    );
    // Off the floor: 20 m out from its middle, 6 m under it, over nothing.
    let below = Vec3::new(CENTRE[0] + 20.0, CENTRE[1] - 6.0, CENTRE[2]);
    w.run.put(below, 0.0);
    let mut lowest = f32::MAX;
    let mut moved = 0.0f32;
    let mut held = 0u32;
    let mut most = 0usize;
    // Where each stands half a second into the hold, once the run each was
    // on (a nip, the chase) has slid out, and how far any goes after.
    let mut settled: Option<Vec<Vec3>> = None;
    let mut after = 0.0f32;
    for _ in 0..90 {
        w.rest(1);
        let me = w.run.hero().pivot;
        let under = me.y < CENTRE[1] - 1.0;
        if under {
            held += 1;
            most = most.max(holding(&w).unwrap_or(0));
        }
        let now: Vec<Vec3> = up
            .iter()
            .map(|(h, at)| w.run.world.actor(*h).map_or(*at, |a| a.position))
            .collect();
        if under && held == 30 {
            settled = Some(now.clone());
        }
        if let Some(from) = settled.as_ref().filter(|_| under) {
            for (a, b) in from.iter().zip(&now) {
                after = after.max((a.x - b.x).hypot(a.z - b.z));
            }
        }
        for (h, at) in &up {
            if let Some(a) = w.run.world.actor(*h).filter(|a| !a.removed) {
                lowest = lowest.min(a.position.y);
                // What the hold holds: how far each goes while he's under.
                if under {
                    moved = moved.max((a.position.x - at.x).hypot(a.position.z - at.z));
                }
            }
        }
    }
    println!(
        "{held} steps under the floor, the avoider holding {most} at most: the wave's lowest {lowest:.2} (the floor {}), moved at most {moved:.2} m while he was, {after:.2} m once it settled",
        CENTRE[1]
    );
    assert!(held > 30, "he never went under");
    assert!(
        settled.is_some() && after < 0.5,
        "the hold let one on at him: {after} m after it settled"
    );
    assert!(most >= up.len(), "the avoider held {most} of {}", up.len());
    assert!(
        lowest > CENTRE[1] - 2.0,
        "an enemy followed him off: {lowest}"
    );
    assert!(w.walked.stops.is_empty(), "{:#?}", w.walked.stops);
}

/// Level 201's arena's middle (`arenaCenter`), metres.
const ARENA: [f32; 3] = [-198.16, 24.05, 76.91];

/// Set down past the fifth gate and walked through its two eyeballs into
/// the arena, whose intro plays and is waited out, as the walk goes.
fn into_the_arena(w: &mut Walker) {
    w.run
        .put(guac_motion::seam::Vec3::new(-175.8, 26.0, 22.2), 0.0);
    w.rest(30);
    assert!(w.stretch(
        "h -180.3 20.7 20; a 150; s 30; w -173.2 22.2; w -171.2 24.2; w -168.2 25.2; w -165.2 26.2; w -162.8 27.8; w -162.8 31.8; w -160.2 32.2; h -158.6 34.3 20; a 150; w -162.8 30.2; w -163.2 26.8; w -166.8 26.2; w -168.2 28.8; w -172.2 28.8; w -175.8 29.2; w -175.8 33.2; w -175.8 37.2; w -175.8 41.2; s 120; cs; s 200"
    ));
}

/// The arena's foes a kid fights on its floor: awake, within 40 m of its
/// middle and 2 m of his height, their entry over (one still on its leap
/// is on the rim, out of his reach), nearest first.
fn arena_foes(w: &Walker) -> Vec<(Handle, guac_motion::seam::Vec3)> {
    let run = &w.run;
    let me = run.hero().pivot;
    let mut foes: Vec<(Handle, guac_motion::seam::Vec3)> = run
        .world
        .creatures()
        .into_iter()
        .chain(run.world.clones())
        .filter(|h| is_foe(&run.world.name(*h)))
        .filter(|h| {
            run.vm
                .placement_of(*h)
                .is_some_and(|i| !run.vm.removed(i) && !run.vm.asleep(i))
        })
        .filter_map(|h| {
            run.world
                .actor(h)
                .filter(|a| !a.removed)
                .map(|a| (h, a.position))
        })
        .filter(|(_, p)| (p.x - ARENA[0]).hypot(p.z - ARENA[2]) < 40.0)
        .filter(|(_, p)| (p.y - me.y).abs() < 2.0)
        .filter(|(h, _)| !queue_runs(w, *h))
        .collect();
    foes.sort_by(|a, b| a.1.distance(me).total_cmp(&b.1.distance(me)));
    foes.dedup_by_key(|f| f.0);
    foes
}

/// One foe of the arena's battle: its name, the step it's first up and
/// where, whether its entry's action queue has run, and the step that
/// queue ended and where it stood then.
struct Entry {
    name: String,
    first: (u32, guac_motion::seam::Vec3),
    ran: bool,
    end: Option<(u32, guac_motion::seam::Vec3)>,
    hp: Option<f32>,
}

/// A foe's health as its scripts hold it.
fn foe_health(w: &Walker, h: Handle) -> Option<f32> {
    let vm = &w.run.vm;
    let d = vm
        .local(vm.placement_of(h)?, "description")
        .map(|v| vm.value(v))?;
    let c = vm.field(d, "creature info").map(|v| vm.value(v))?;
    vm.field(c, "hp").map(|v| vm.value(v))?.as_f32()
}

/// The commander the arena's script set up (its `commanderactor`).
fn commander(w: &Walker) -> Option<Handle> {
    let castle = w.run.placement("castleArena_script");
    match w
        .run
        .vm
        .local(castle, "commanderactor")
        .map(|v| w.run.vm.value(v))
    {
        Some(guac_script::Value::Entity(h)) => Some(h),
        _ => None,
    }
}

/// The commander's health as the arena's script reads it.
fn commander_health(w: &Walker) -> Option<f32> {
    let vm = &w.run.vm;
    let castle = w.run.placement("castleArena_script");
    let info = vm.local(castle, "commanderinfo").map(|v| vm.value(v))?;
    vm.field(info, "hp").map(|v| vm.value(v))?.as_f32()
}

/// openspec AS.201: the heavy elf over the arena's first wave is its
/// commander, Brock as his own heavy elf in his hat (`Wave Master - Setup
/// Commander`, the castle's `Real Brock`): made on his podium by its intro
/// path's place, 12 m over the floor, and held there under designer
/// control through every wave (his action queue held with it, his own
/// behaviour disabled), out of the waves and their avoider. Once the last
/// wave ends Brock's battle scene, his script clears that control and walks
/// him down his enter-combat path to the floor, where the castle's reveal
/// plays (within 2 ft of the middle's height, the castle's own check) and
/// his fight runs: hurt past 90 % and 50 % he brings a wave of life mages
/// each, beaten the dying Brock, the loot and the outro. Every other foe the
/// waves bring (Chompies, Elf Nears, lobbers, life mages) leaps in off the
/// rim and ends its entry on the floor. A kid's fight on the floor, the
/// nearest whose entry is over, his first attack every 20 steps within
/// 5 m; the hero topped up where his scripts hold his health, counted.
#[test]
#[ignore = "reads the Giants dump"]
fn its_arenas_commander_comes_down_after_the_waves_and_is_beaten() {
    use guac_motion::seam::Vec3;
    println!("load at start: {}", load());
    let mut w = fresh();
    into_the_arena(&mut w);
    let castle = w.run.placement("castleArena_script");
    let (_, podium) = w.run.placed("castleArena_Commander_Intro");
    let way = waypoints("castleArena_Commander_EnterCombatPath");
    let foot = *way.last().unwrap();
    let start = w.run.steps;
    // Each foe the battle brings: its name, the step it's first up and
    // where, whether its entry's queue has run, and the step that queue
    // ended and where it stood then.
    let mut entries: HashMap<Handle, Entry> = HashMap::new();
    let mut brock_scene: Option<(u32, Option<u32>)> = None;
    let mut reveal: Option<u32> = None;
    // Through the waves: his farthest off his podium and lowest over the
    // floor, his health; after Brock's scene: the step he's down, where.
    let (mut off_podium, mut lowest_up) = (0.0f32, f32::MAX);
    let mut full: Option<f32> = None;
    let mut down: Option<(u32, Vec3)> = None;
    let mut least: Option<f32> = None;
    // The step he's beaten, his health under 1 (the castle's own check).
    let mut beaten: Option<u32> = None;
    let mut since_moved = (w.run.hero().pivot, 0u32);
    let mut k = 0u32;
    let ended = |w: &Walker| {
        w.run.vm.removed(castle)
            || w.run
                .vm
                .behaviour(castle)
                .is_some_and(|b| b.eq_ignore_ascii_case("end"))
    };
    while !ended(&w) {
        assert!(w.run.steps < start + 40_000, "the battle never ended");
        k += 1;
        let scene = cutscene_name(&w.run);
        let in_brock = scene.as_deref() == Some("IGC_Arena_BrockBattle");
        match brock_scene {
            None if in_brock => brock_scene = Some((w.run.steps, None)),
            Some((from, None)) if !in_brock => brock_scene = Some((from, Some(w.run.steps))),
            _ => {}
        }
        if scene.as_deref() == Some("IGC_Elf_Heavy_Reveal") && reveal.is_none() {
            reveal = Some(w.run.steps);
        }
        let brock = commander(&w);
        if let Some(c) = brock.and_then(|h| w.run.world.actor(h)).map(|a| a.position) {
            match brock_scene {
                None => {
                    off_podium = off_podium.max((c.x - podium.x).hypot(c.z - podium.z));
                    lowest_up = lowest_up.min(c.y - ARENA[1]);
                    full = commander_health(&w).or(full);
                }
                Some((_, Some(_))) if down.is_none() && (c.y - ARENA[1]).abs() < 0.61 => {
                    down = Some((w.run.steps, c));
                }
                _ => {}
            }
            if let Some(h) = commander_health(&w).filter(|_| down.is_some()) {
                least = Some(least.map_or(h, |l: f32| l.min(h)));
                if h < 1.0 && beaten.is_none() {
                    beaten = Some(w.run.steps);
                }
            }
        }
        for h in w
            .run
            .world
            .creatures()
            .into_iter()
            .chain(w.run.world.clones())
        {
            let name = w.run.world.name(h);
            if !is_foe(&name) || Some(h) == brock {
                continue;
            }
            let Some(a) = w.run.world.actor(h).filter(|a| !a.removed) else {
                continue;
            };
            if (a.position.x - ARENA[0]).hypot(a.position.z - ARENA[2]) > 40.0 {
                continue;
            }
            let e = entries.entry(h).or_insert(Entry {
                name,
                first: (w.run.steps, a.position),
                ran: false,
                end: None,
                hp: None,
            });
            let runs = queue_runs(&w, h);
            e.ran |= runs;
            if e.ran && !runs && e.end.is_none() {
                e.end = Some((w.run.steps, a.position));
                e.hp = foe_health(&w, h);
            }
        }
        // The kid's fight.
        let me = w.run.hero().pivot;
        let target = arena_foes(&w).first().map(|f| f.1);
        let (stick, attack) = match target {
            Some(t) => {
                let far = (t.x - me.x).hypot(t.z - me.z);
                (
                    w.toward([t.x, t.z], if far > 2.5 { 1.0 } else { 0.35 }),
                    far <= 5.0 && k.is_multiple_of(20),
                )
            }
            None => (w.toward([ARENA[0], ARENA[2]], 0.5), false),
        };
        if me.distance(since_moved.0) > 0.5 {
            since_moved = (me, 0);
        } else {
            since_moved.1 += 1;
        }
        if since_moved.1 > 240 {
            // Held up 4 s: a step back toward the middle.
            for _ in 0..30 {
                let s = w.toward([ARENA[0], ARENA[2]], 1.0);
                w.step(s, [false; 4]);
            }
            since_moved = (w.run.hero().pivot, 0);
            continue;
        }
        w.step(stick, [attack, false, false, false]);
    }
    // The castle spawns the outro as it goes to its end.
    for _ in 0..120 {
        if cutscene_name(&w.run).is_some() {
            break;
        }
        w.rest(1);
    }
    let outro = cutscene_name(&w.run).filter(|n| n == "IGC_Arena_Outro");
    println!(
        "the battle {} steps, {} top-ups: on his podium {:.2} m off it at most, {:.2} m over the floor at least, health {full:?}; Brock's scene {brock_scene:?}, down {down:?} ({:.2} m from his path's foot {foot:?}), the reveal at {reveal:?}, his health down to {least:?}, beaten at {beaten:?}, the outro {outro:?}",
        w.run.steps - start,
        w.walked.topups.len(),
        off_podium,
        lowest_up,
        down.map_or(f32::NAN, |(_, c)| (c.x - foot[0]).hypot(c.z - foot[2])),
    );
    // The waves, made before Brock's scene, and the life mages and lobbers
    // his hurts call after it, some of whom the battle's end sends off
    // mid-entry (at his defeat the castle walks every one of the wave's to
    // an exit point).
    let brock_from = brock_scene.map_or(u32::MAX, |b| b.0);
    let (waves, later): (Vec<&Entry>, Vec<&Entry>) =
        entries.values().partition(|e| e.first.0 < brock_from);
    let mut kinds: HashMap<&str, (u32, u32, f32)> = HashMap::new();
    for e in waves.iter().chain(&later) {
        let k = kinds.entry(e.name.as_str()).or_default();
        k.0 += 1;
        if let Some((_, at)) = e.end {
            k.1 += 1;
            k.2 = k.2.max((at.y - ARENA[1]).abs());
        }
    }
    for e in waves.iter().chain(&later) {
        if let Some((step, at)) = e.end.filter(|(_, at)| (at.y - ARENA[1]).abs() >= 0.5) {
            println!(
                "  off the floor: {} from {:?}, ended {step} at {at}, health {:?}",
                e.name, e.first, e.hp
            );
        }
    }
    let cut_short: Vec<String> = later
        .iter()
        .filter(|e| e.end.is_none())
        .map(|e| format!("{} from {} at {}", e.name, e.first.1, e.first.0))
        .collect();
    println!(
        "the battle's foes (made, entries ended, farthest off the floor's height as one ended): {kinds:?}; {} in the waves, {} after Brock's scene, cut short by the battle's end: {cut_short:?}",
        waves.len(),
        later.len()
    );
    assert!(full.is_some(), "no commander through the waves");
    assert!(off_podium < 1.0, "off his podium: {off_podium}");
    assert!(lowest_up > 10.0, "down among the waves: {lowest_up}");
    let (_, Some(scene_end)) = brock_scene.expect("Brock's battle scene") else {
        panic!("Brock's battle scene never ended");
    };
    let (down_at, c) = down.expect("never came down to the floor");
    assert!(
        down_at - scene_end < 600,
        "down {} steps after the scene",
        down_at - scene_end
    );
    assert!(
        (c.x - foot[0]).hypot(c.z - foot[2]) < 2.0,
        "down off his path: {c} against {foot:?}"
    );
    assert!(
        reveal.is_some_and(|r| r >= down_at.saturating_sub(30)),
        "the reveal {reveal:?}, down {down_at}"
    );
    assert!(
        least.is_some_and(|l| l < full.unwrap() * 0.5),
        "never fought: {least:?} of {full:?}"
    );
    assert!(outro.is_some(), "no outro: {:?}", w.walked.scenes);
    assert!(waves.len() >= 30, "the waves' foes: {}", waves.len());
    // An entry ends on the floor, or with the foe beaten on its way in.
    let on_floor = |e: &&Entry| {
        e.end.is_some_and(|(_, at)| (at.y - ARENA[1]).abs() < 0.5)
            || (e.end.is_some() && e.hp.is_some_and(|h| h <= 0.0))
    };
    assert!(
        waves.iter().all(on_floor),
        "a wave's entry off the floor or never over: {kinds:?}"
    );
    let beaten = beaten.expect("never beaten");
    assert!(
        later
            .iter()
            .filter(|e| e.end.is_some_and(|(step, _)| step < beaten))
            .all(on_floor),
        "a later entry off the floor: {kinds:?}"
    );
    assert!(w.walked.stops.is_empty(), "{:#?}", w.walked.stops);
    println!("load at end: {}", load());
}

/// Level 201's push-block puzzle's lower floor (the au-201-elves lane's
/// reading): the dry channel and its basins sit 3.7 m under the puzzle's
/// top, and its one way back up is the ramp at the north basin's middle
/// (x -106 to -98, z -54 to -44), up to the top by the second house's door.
/// A kid off the puzzle lands on that floor: the Mac drivers' two stops, in
/// the north basin's west end after its first block and in the channel by
/// the side blocks' bridge, and the channel's south end and its south basin,
/// each walked north along the floor and up the ramp, never higher than the
/// top's 13.9 m nor out of it. The walk's own way takes the same ramp out of
/// the south basin past Setup_005's blocks.
#[test]
#[ignore = "reads the Giants dump"]
fn its_push_blocks_lower_floor_leads_back_up_its_ramp() {
    use guac_motion::seam::Vec3;
    const RAMP: [[f32; 2]; 5] = [
        [-101.0, -34.0],
        [-102.0, -40.0],
        [-102.0, -45.0],
        [-102.5, -50.0],
        [-103.0, -57.0],
    ];
    println!("load at start: {}", load());
    let mut w = fresh();
    for (from, label) in [
        ([-113.5, 10.4, -35.2], "the north basin's west end"),
        ([-98.2, 10.4, -22.8], "the channel by the side blocks"),
        ([-100.5, 10.4, -18.0], "the channel's south end"),
        ([-95.0, 10.4, -10.0], "the south basin"),
    ] {
        w.run.put(Vec3::from_array(from), 0.0);
        w.rest(30);
        let landed = w.run.hero().pivot;
        let mut legs = Vec::new();
        for to in std::iter::once([-100.5, -26.0]).chain(RAMP) {
            for _ in 0..600 {
                let me = w.run.hero().pivot;
                if (me.x - to[0]).hypot(me.z - to[1]) < 1.0 {
                    break;
                }
                let s = w.toward(to, 1.0);
                w.step(s, [false; 4]);
            }
            legs.push(w.run.hero().pivot);
        }
        let end = w.run.hero().pivot;
        println!("{label}: landed {landed}, up the ramp to {end}, by way of {legs:?}");
        assert!(landed.y < 10.5, "{label}: not on the floor: {landed}");
        assert!(end.y > 13.5, "{label}: never back up: {end}");
        assert!(
            (end.x + 103.0).hypot(end.z + 57.0) < 1.0,
            "{label}: up somewhere else: {end}"
        );
    }
    assert!(w.walked.stops.is_empty(), "{:#?}", w.walked.stops);
    println!("load at end: {}", load());
}

/// openspec AS.219: the channel's side blocks under a kid's held pushes, as
/// the walk and the Mac's driver push them since. Each push moves a block
/// one width (15 ft) along its track and no further: block 7, pushed east
/// off the west plateau, drops into the channel's west half; the top
/// block, pushed south twice into its lane, then held east, goes onto the
/// dropped one's top and over into the channel's east half beside it, by
/// the activator. Its landing wakes the special block there and the
/// activator takes block 7 off and wakes the other, the dam he walks over
/// without ever dropping into the channel.
#[test]
#[ignore = "reads the Giants dump"]
fn its_side_blocks_land_under_a_kids_held_pushes() {
    let w = walked();
    for p in &w.pushes {
        println!("{p:?}");
    }
    let rests = |block: &str| -> Vec<[f32; 3]> {
        w.pushes
            .iter()
            .filter(|p| p.block == block)
            .flat_map(|p| p.moves.iter().map(|m| m.1))
            .collect()
    };
    let near = |a: [f32; 3], b: [f32; 3]| {
        (a[0] - b[0]).abs() < 0.1 && (a[1] - b[1]).abs() < 0.1 && (a[2] - b[2]).abs() < 0.1
    };
    let block_7 = rests("Push_Block_Template(7)");
    assert_eq!(block_7.len(), 1, "{block_7:?}");
    assert!(near(block_7[0], [-104.09, 10.22, -22.74]), "{block_7:?}");
    let top = rests("EPush_Block_Template_Stack_Top");
    let want = [
        [-113.19, 13.88, -27.65],
        [-113.19, 13.88, -23.08],
        [-108.62, 13.88, -23.08],
        [-104.05, 13.88, -23.08],
        [-99.48, 10.16, -23.08],
    ];
    assert_eq!(top.len(), want.len(), "{top:?}");
    for (got, want) in top.iter().zip(want) {
        assert!(near(*got, want), "{top:?}");
    }
    let last = w.pushes.last().expect("pushes");
    assert!(last.off, "the top block landed and went: {last:?}");
    for gone in [
        "Push_Block_Template(7)",
        "EPush_Block_Template_Stack_Top",
        "Activator_Special_Block",
    ] {
        assert!(w.removed(gone).is_some(), "{gone}: {:?}", w.of(gone));
    }
    // As the dam's stretch ends: later stretches push the specials on.
    let (_, dam, _) = w
        .stretches
        .iter()
        .find(|s| s.0.starts_with("the channel: the top"))
        .expect("the dam's stretch");
    for gone in ["Push_Block_Template(7)", "Activator_Special_Block"] {
        assert!(w.removed(gone).is_some_and(|s| s <= *dam), "{gone}");
    }
    for woken in ["Special_Push_Block", "Special_Push_Block(1)"] {
        assert!(
            w.of(woken)
                .into_iter()
                .rfind(|s| s.step <= *dam)
                .is_some_and(|s| s.awake && s.behaviour == "1. wait for push"),
            "{woken}: {:?}",
            w.of(woken)
        );
    }
    let lows: Vec<&(&str, f32)> = w
        .lowest
        .iter()
        .filter(|l| {
            l.0.starts_with("the channel: the side") || l.0.starts_with("the channel: the top")
        })
        .collect();
    assert_eq!(lows.len(), 2, "{:?}", w.lowest);
    assert!(
        lows.iter().all(|l| l.1 > 13.0),
        "into the channel: {lows:?}"
    );
}

/// openspec AS.219, the review: the channel's side blocks pushed out of
/// order, as a kid may. The top block held south into its lane before block
/// 7 is down stands against block 7, so neither goes east: block 7's push
/// spot is under the top block. No script resets them; a push north from
/// the plateau south of the lane takes the top block back a span, and the
/// pushes in order then make the dam he walks over.
#[test]
#[ignore = "reads the Giants dump"]
fn its_side_blocks_pushed_out_of_order_are_pushed_back() {
    let mut w = Walker::on_the_way();
    for (name, plan) in WAY {
        if name.starts_with("the channel: the side") {
            break;
        }
        assert!(w.stretch(plan), "{name}");
    }
    let at = |w: &Walker, n: &str| {
        let a = w.run.world.actor(w.run.placed(n).0).unwrap();
        (a.position.to_array(), a.removed)
    };
    let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.1);
    const TOP: &str = "EPush_Block_Template_Stack_Top";
    const SEVEN: &str = "Push_Block_Template(7)";
    let lane = [-113.19, 13.88, -23.08];
    let seven = [-108.66, 13.88, -22.74];
    // Into its lane first: block 7 stands in its way east.
    assert!(w.stretch(&format!("w -113.2 -33; k -113.2 -10 {TOP}")));
    assert!(near(at(&w, TOP).0, lane), "{:?}", at(&w, TOP));
    assert!(!w.stretch(&format!(
        "w -113.2 -33; w -117.8 -31; w -117.8 -23; k -80 -23.08 {TOP}"
    )));
    assert!(near(at(&w, TOP).0, lane), "{:?}", at(&w, TOP));
    assert!(near(at(&w, SEVEN).0, seven), "{:?}", at(&w, SEVEN));
    // Back north from the plateau south of the lane.
    assert!(w.stretch("w -117.8 -19; w -113.2 -18.5"));
    assert!(w.run.hero().pivot.y > 13.5, "{}", w.run.hero().pivot);
    assert!(w.stretch(&format!("k -113.2 -40 {TOP}")));
    assert!(
        near(at(&w, TOP).0, [-113.19, 13.88, -27.65]),
        "{:?}",
        at(&w, TOP)
    );
    // Then in order: block 7 east, the top block south and east onto the dam.
    w.walked.low = None;
    assert!(w.stretch(&format!(
        "w -117.8 -19; w -117.8 -22.7; w -112 -22.7; k -80 -22.7 {SEVEN}; w -117.8 -22.7; w -117.8 -31; w -113.2 -33; k -113.2 -10 {TOP}; w -117.8 -31; w -117.8 -22.7; k -80 -22.7 {TOP} 3; w -100 -22.7; w -94 -24; s 60"
    )));
    for p in &w.walked.pushes {
        println!("{p:?}");
    }
    let (top, off) = at(&w, TOP);
    assert!(off && near(top, [-99.48, 10.16, -23.08]), "{top:?} {off}");
    assert!(at(&w, SEVEN).1 && at(&w, "Activator_Special_Block").1);
    let me = w.run.hero().pivot;
    let low = w.walked.low.unwrap_or(me.y);
    println!("over the dam at {me}, lowest {low:.2}");
    assert!(me.x > -96.0 && low > 13.0, "{me} lowest {low}");
    assert!(w.walked.stops.is_empty(), "{:#?}", w.walked.stops);
}

/// openspec AS.229's review, on AS.219: the channel's side blocks pushed by
/// a Giant, Tree Rex's capsule as the TV builds it (2.08 m round, 4.29 m
/// tall) in place of Eruptor's sphere from the channel on. His shape meets
/// block 7 some 1.2 m sooner than Eruptor's, so his walk to the hold's start
/// may push it before the hold does (the review's Mac run did): wherever it
/// was pushed, it comes to rest in the pit where Eruptor's push leaves it,
/// the top block's pushes land it on the dam, and he walks over it without
/// dropping into the channel.
#[test]
#[ignore = "reads the Giants dump"]
fn its_side_blocks_land_under_a_giants_held_pushes() {
    use guac_motion::seam::{Quat, Shape, Vec3};
    let mut w = Walker::on_the_way();
    for (name, plan) in WAY {
        if name.starts_with("the channel: the side") {
            break;
        }
        assert!(w.stretch(plan), "{name}");
    }
    w.run.hero_mut().set_solid(guac_motion::solid::HavokSolid {
        shape: Shape::Capsule {
            radius: 2.0836,
            half_segment: 1.1049,
        },
        centre: Vec3::new(0.0, 3.2385, 0.0),
        rotation: Quat::IDENTITY,
    });
    let at = |w: &Walker, n: &str| {
        let a = w.run.world.actor(w.run.placed(n).0).unwrap();
        (a.position.to_array(), a.removed)
    };
    let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.1);
    const TOP: &str = "EPush_Block_Template_Stack_Top";
    const SEVEN: &str = "Push_Block_Template(7)";
    let pit = [-104.09, 10.22, -22.74];
    w.walked.low = None;
    assert!(w.stretch("w -113.2 -33; w -117.8 -31; w -117.8 -22.7"));
    let to_start = w.stretch("w -112 -22.7; s 120");
    let early = near(at(&w, SEVEN).0, pit) || at(&w, SEVEN).1;
    println!(
        "the walk to block 7's hold: reached {to_start}, block 7 down already {early}: {:?}",
        at(&w, SEVEN)
    );
    if !early {
        assert!(
            w.stretch(&format!("k -80 -22.7 {SEVEN}")),
            "{:?}",
            at(&w, SEVEN)
        );
    }
    let seven = w
        .walked
        .states
        .iter()
        .rfind(|s| s.name == SEVEN)
        .map(|s| s.behaviour.clone());
    println!(
        "block 7 at {:?}, its last behaviour {seven:?}",
        at(&w, SEVEN)
    );
    assert!(
        near(at(&w, SEVEN).0, pit) || at(&w, SEVEN).1,
        "{:?}",
        at(&w, SEVEN)
    );
    assert!(w.stretch(&format!(
        "w -117.8 -22.7; w -117.8 -31; w -113.2 -33; k -113.2 -10 {TOP}; w -117.8 -31; w -117.8 -22.7; k -80 -22.7 {TOP} 3; w -100 -22.7; w -94 -24; s 60"
    )));
    for p in &w.walked.pushes {
        println!("{p:?}");
    }
    let (top, off) = at(&w, TOP);
    assert!(off && near(top, [-99.48, 10.16, -23.08]), "{top:?} {off}");
    let me = w.run.hero().pivot;
    let low = w.walked.low.unwrap_or(me.y);
    println!("over the dam at {me}, lowest {low:.2}");
    assert!(me.x > -96.0 && low > 13.0, "{me} lowest {low}");
    assert!(w.walked.stops.is_empty(), "{:#?}", w.walked.stops);
}

/// openspec AS.200: the life island's ambush. A hero on the island past
/// the first vine bridge wakes its initializer, which defines a minion boss
/// battle: the phase director's summon cutscene brings three evil Stealth
/// Elves in through the portal's entry beam, each on Stealth Elf's own
/// scripts, walked as a creature, with a minion controller, its button
/// controllers and its AI (`026_StealthElf_AI`), which bull-rushes him,
/// presses the elf's attack and smokes away; a kid's fight beats each (the
/// nearest, his first attack every 20 steps within 5 m, topped up where his
/// scripts hold his health, counted), the defeated cutscene after each,
/// then the victory phase ends the battle and takes the initializer off,
/// which opens the second bridge's pan; he walks onto its switch and the
/// bridge grows. The battle's camera is left off (AS.210): the gameplay
/// camera follows him through it.
#[test]
#[ignore = "reads the Giants dump"]
fn its_life_islands_ambush_is_fought_and_opens_the_second_bridge() {
    use guac_motion::seam::Vec3;
    println!("load at start: {}", load());
    let mut w = fresh();
    let (init, _) = w.run.placed("Phase Director Initializer 201 Minion");
    let (bridge, _) = w.run.placed("Activator_Template(2)");
    let (_, switch) = w.run.placed("Pan_Activate(1)");
    let director = w.run.placement("PhaseDirector");
    w.run.put(Vec3::new(70.5, 30.0, -75.0), 0.0);
    w.rest(30);
    let start = w.run.steps;
    // Each evil elf: the step it's first up, its least health, the step
    // it's beaten; the director's behaviours in order; the hero's health
    // drops while one stands.
    let mut evil: HashMap<Handle, (u32, f32, Option<u32>)> = HashMap::new();
    let mut director_went: Vec<String> = Vec::new();
    let mut rushes = 0u32;
    let mut hurts = 0u32;
    let mut last_health = w.run.health();
    let (mut ended, mut grown) = (None, None);
    for k in 0..9000u32 {
        let me = w.run.hero().pivot;
        let up: Vec<(Handle, Vec3)> = w
            .run
            .world
            .clones()
            .into_iter()
            .filter(|h| w.run.world.name(*h) == "026_StealthElf_Evil")
            .filter_map(|h| {
                w.run
                    .world
                    .actor(h)
                    .filter(|a| !a.removed)
                    .map(|a| (h, a.position))
            })
            .collect();
        let target = up
            .iter()
            .filter(|(h, _)| foe_health(&w, *h).is_some_and(|hp| hp > 0.0))
            .min_by(|a, b| a.1.distance(me).total_cmp(&b.1.distance(me)))
            .map(|e| [e.1.x, e.1.z]);
        let (stick, attack) = match (k < 300, target) {
            (true, _) => (w.toward([70.12, -60.0], 1.0), false),
            // The battle over, onto the second bridge's switch by its foot.
            (false, _) if ended.is_some() => (w.toward([switch.x, switch.z], 1.0), false),
            (false, Some(t)) => {
                let far = (t[0] - me.x).hypot(t[1] - me.z);
                (
                    w.toward(t, if far > 2.5 { 1.0 } else { 0.35 }),
                    far <= 5.0 && k.is_multiple_of(20),
                )
            }
            _ => (Stick::new(0.0, 0.0), false),
        };
        w.step(stick, [attack, false, false, false]);
        for (h, _) in &up {
            let hp = foe_health(&w, *h).unwrap_or(0.0);
            let e = evil.entry(*h).or_insert((w.run.steps, hp, None));
            e.1 = e.1.min(hp);
            if hp <= 0.0 && e.2.is_none() {
                e.2 = Some(w.run.steps);
            }
        }
        let health = w.run.health();
        if let (Some(was), Some(now)) = (last_health, health)
            && now < was
            && !up.is_empty()
        {
            hurts += 1;
        }
        last_health = health;
        let vm = &w.run.vm;
        if let Some(b) = vm.behaviour(director)
            && director_went.last().map(String::as_str) != Some(b)
        {
            director_went.push(b.to_owned());
        }
        rushes += w
            .run
            .world
            .clones()
            .into_iter()
            .filter(|h| w.run.world.name(*h) == "026_StealthElf_AI")
            .filter_map(|h| vm.placement_of(h).and_then(|id| vm.behaviour(id)))
            .filter(|b| *b == "bull rush")
            .count() as u32;
        if ended.is_none() && vm.placement_of(init).is_some_and(|id| vm.removed(id)) {
            ended = Some(w.run.steps);
        }
        if grown.is_none()
            && vm
                .placement_of(bridge)
                .and_then(|id| vm.behaviour(id))
                .is_some_and(|b| b.starts_with('5'))
        {
            grown = Some(w.run.steps);
            break;
        }
    }
    let mut elves: Vec<_> = evil.values().copied().collect();
    elves.sort_by_key(|e| e.0);
    println!(
        "{} steps: the elves (up, least health, beaten) {elves:?}; the director {director_went:?}; their AIs' rush steps {rushes}; the hero hurt {hurts} times while one stood, {} top-ups; the battle over at {ended:?}, the second bridge grown at {grown:?}",
        w.run.steps - start,
        w.walked.topups.len()
    );
    assert_eq!(elves.len(), 3, "the three summoned: {elves:?}");
    assert!(
        elves.iter().all(|e| e.2.is_some()),
        "each beaten: {elves:?}"
    );
    for b in [
        "minion summon cutscene",
        "phase update",
        "minion defeated cutscene",
    ] {
        assert!(
            director_went.iter().any(|d| d == b),
            "{b}: {director_went:?}"
        );
    }
    assert!(rushes > 0, "their AIs never rushed him");
    assert!(hurts > 0, "they never hurt him");
    let ended = ended.expect("the battle never ended");
    assert!(ended > elves.iter().filter_map(|e| e.2).max().unwrap());
    assert!(
        grown.is_some_and(|g| g > ended),
        "the second bridge: {grown:?}"
    );
    // Its camera off the listing, the gameplay camera following him
    // through it (stand-in ledger: `boss-camera`).
    let camera = w.run.placement("BossCamera");
    assert_eq!(w.run.vm.behaviour(camera), None, "the boss camera ran");
    assert!(w.walked.stops.is_empty(), "{:#?}", w.walked.stops);
    println!("load at end: {}", load());
}

/// The au-201-elves review (openspec AS.200): a hero taken off before his
/// entry beam activated him has his beam cleared
/// (`scripts::clear_entry_beams`, the deactivate path's), and only his: an
/// enemy minion's beam carries no controller. Cleared the step the life
/// island's summon has made its three beams, all three still land, each
/// evil Stealth Elf made with its AI, and the director goes on past its
/// summon; with every beam cleared none of them lands and the battle never
/// ends, the second bridge with it.
#[test]
#[ignore = "reads the Giants dump"]
fn its_ambushs_beams_outlast_a_heros_cleared_one() {
    use guac_motion::seam::Vec3;
    println!("load at start: {}", load());
    let mut w = fresh();
    let director = w.run.placement("PhaseDirector");
    w.run.put(Vec3::new(70.5, 30.0, -75.0), 0.0);
    w.rest(30);
    let start = w.run.steps;
    let alive = |w: &Walker, name: &str| {
        w.run
            .world
            .clones()
            .into_iter()
            .filter(|h| w.run.world.name(*h) == name)
            .filter(|h| w.run.world.actor(*h).is_some_and(|a| !a.removed))
            .count()
    };
    let mut cleared = None;
    let (mut elves, mut ais) = (0, 0);
    for _ in 0..900u32 {
        let n = guacamole::scripts::entry_beam_count(&mut w.run.vm).unwrap_or(0);
        if cleared.is_none() && n > 0 {
            w.run
                .with_host(guacamole::scripts::clear_entry_beams)
                .unwrap_or_else(|h| panic!("{h}"));
            let left = guacamole::scripts::entry_beam_count(&mut w.run.vm);
            cleared = Some((w.run.steps, n, left));
        }
        let s = w.toward([70.12, -60.0], 1.0);
        w.step(s, [false; 4]);
        elves = alive(&w, "026_StealthElf_Evil");
        ais = alive(&w, "026_StealthElf_AI");
        let summoning = w.run.vm.behaviour(director) == Some("minion summon cutscene");
        if elves == 3 && ais == 3 && !summoning {
            break;
        }
    }
    let past = w.run.vm.behaviour(director).map(str::to_owned);
    println!(
        "the beams cleared at {cleared:?} (step, beams, beams after); {} steps on: {elves} evil elves up, {ais} AIs, the director {past:?}",
        w.run.steps - start
    );
    let (_, made, left) = cleared.expect("the summon's beams");
    assert_eq!(made, 3, "the summon's three beams");
    assert_eq!(
        left,
        Some(3),
        "a hero's clean-up took an enemy minion's beam"
    );
    assert_eq!(elves, 3, "the three landed");
    assert_eq!(ais, 3, "each with its AI");
    assert_ne!(
        past.as_deref(),
        Some("minion summon cutscene"),
        "past the summon"
    );
    assert!(w.walked.stops.is_empty(), "{:#?}", w.walked.stops);
    println!("load at end: {}", load());
}

/// openspec AS.168: the rope bridge over the channel holds the hero by its
/// planks' own solids, no way naming them: set down on it halfway over the
/// channel, 10 m above its floor, he stands on its planks and walks on
/// along them toward its far end, each plank a clone of the bridge's
/// controller's that stands for actors (`Actor::stands_for_actors`). The
/// walk's own way reaches it at its head and Brock's scene takes it out
/// from under him (`level_201_is_walked_from_its_landing_to_the_hub`).
#[test]
#[ignore = "reads the Giants dump"]
fn its_bridge_holds_him_by_its_planks_own_solids() {
    use guac_motion::seam::Vec3;
    const ON: [f32; 3] = [-112.23, 25.0, -77.91];
    const ALONG: [f32; 2] = [-118.86, -65.93];
    let mut w = fresh();
    w.run.put(Vec3::from_array(ON), 0.0);
    w.rest(60);
    let planks = w
        .run
        .world
        .creature_bodies()
        .into_iter()
        .filter(|(h, _, _)| w.run.world.actor(*h).is_some_and(|a| a.stands_for_actors()))
        .count();
    let stood = w.run.hero().pivot;
    let mut low = stood.y;
    for _ in 0..600 {
        let at = w.run.hero().pivot;
        if (at.x - ALONG[0]).hypot(at.z - ALONG[1]) < 1.0 {
            break;
        }
        let stick = w.toward(ALONG, 1.0);
        w.step(stick, [false; 4]);
        low = low.min(w.run.hero().pivot.y);
    }
    let end = w.run.hero().pivot;
    let walked = (end.x - stood.x).hypot(end.z - stood.z);
    println!(
        "{planks} clones standing for actors; stood at {stood}, walked {walked:.2} m to {end}, lowest {low:.2}"
    );
    assert!(planks >= 25, "the planks: {planks}");
    assert!(stood.y > 23.5, "fell through it: {stood}");
    assert!(walked > 8.0, "never got along it: {end}");
    assert!(low > 23.0, "fell through it: {low}");
    assert!(w.walked.stops.is_empty(), "{:#?}", w.walked.stops);
}

/// openspec AS.217: an Elf Lobber's volleys. One of Setup_004's lobbers
/// (`Enemy_Elf_Lobber(12)`), woken as its controller wakes it, with the hero
/// standing still on the bridge's approach 10 m off: each volley is three
/// arrows, one at him and two up to 20 ft off. Each over ground hangs 80 ft
/// up over its reticle on the ground, drops after 0.2-0.8 s, lands on the
/// ground, burns it (its wall of fire, gone half a second on) and is gone
/// 1.5 s after it lands; the one aimed at him lands at his feet and hurts
/// him. One aimed off the ledge falls out of the level; none stands about.
#[test]
#[ignore = "reads the Giants dump"]
fn its_lobbers_volleys_fall_hurt_and_go() {
    use guac_motion::seam::Vec3;
    /// One clone's life: made at, where, its behaviours by step, landed at
    /// (its first `waiting`) and where, gone at.
    #[derive(Debug, Default)]
    struct Life {
        made: u32,
        at: [f32; 3],
        went: Vec<(u32, String)>,
        landed: Option<(u32, [f32; 3])>,
        gone: Option<u32>,
        last: [f32; 3],
    }
    println!("load at start: {}", load());
    let mut w = fresh();
    let (lobber, _) = w.run.placed("Enemy_Elf_Lobber(12)");
    let stand = Vec3::new(-105.8, 24.5, -92.0);
    w.run.put(stand, 180.0);
    w.rest(30);
    assert!(w.run.world.wake(lobber));
    let mut arrows: HashMap<Handle, Life> = HashMap::new();
    let mut fires: HashMap<Handle, (u32, Option<u32>)> = HashMap::new();
    let mut hurts: Vec<(u32, f32, Vec3)> = Vec::new();
    let mut him: HashMap<u32, Vec3> = HashMap::new();
    let mut last = w.run.health();
    for _ in 0..1500u32 {
        w.step(Stick::new(0.0, 0.0), [false; 4]);
        let step = w.run.steps;
        him.insert(step, w.run.hero().pivot);
        for h in w.run.world.clones() {
            let a = w.run.world.actor(h);
            let off = a.is_none_or(|a| a.removed);
            match w.run.world.name(h).as_str() {
                "Elf_Lobber_WallOfFire" => {
                    let f = fires.entry(h).or_insert((step, None));
                    if off && f.1.is_none() {
                        f.1 = Some(step);
                    }
                }
                "Elf_Lobber_Arrow_FromTheSky" => {
                    let at = a.map_or([0.0; 3], |a| a.position.to_array());
                    let l = arrows.entry(h).or_insert_with(|| Life {
                        made: step,
                        at,
                        ..Life::default()
                    });
                    let beh = w
                        .run
                        .vm
                        .placement_of(h)
                        .and_then(|i| w.run.vm.behaviour(i))
                        .unwrap_or("-")
                        .to_owned();
                    if l.went.last().map(|b| &b.1) != Some(&beh) {
                        if beh == "waiting" {
                            l.landed = Some((step, at));
                        }
                        l.went.push((step, beh));
                    }
                    if off && l.gone.is_none() {
                        l.gone = Some(step);
                    }
                    l.last = at;
                }
                _ => {}
            }
        }
        let now = w.run.health();
        if let (Some(a), Some(b)) = (last, now)
            && b < a
        {
            hurts.push((step, a - b, w.run.hero().pivot));
        }
        last = now;
    }
    let end = w.run.steps;
    let mut lives: Vec<&Life> = arrows.values().collect();
    lives.sort_by_key(|l| l.made);
    for l in &lives {
        println!("{l:?}");
    }
    println!("hurts {hurts:?}; fires {fires:?}");
    // Volleys of three, at least three of them.
    let mut volleys: HashMap<u32, usize> = HashMap::new();
    for l in &lives {
        *volleys.entry(l.made).or_default() += 1;
    }
    assert!(volleys.len() >= 3, "{volleys:?}");
    assert!(volleys.values().all(|&n| n == 3), "{volleys:?}");
    let landed: Vec<&&Life> = lives.iter().filter(|l| l.landed.is_some()).collect();
    assert!(landed.len() >= 6, "{} landed", landed.len());
    for l in &landed {
        let (at, down) = l.landed.unwrap();
        // 80 ft up, then down where it was made.
        assert!(
            (l.at[1] - down[1] - 24.384).abs() < 0.1,
            "made at {:?}, down at {down:?}",
            l.at
        );
        assert!((l.at[0] - down[0]).abs() < 1e-3 && (l.at[2] - down[2]).abs() < 1e-3);
        let falling = l.went.iter().find(|b| b.1 == "falling").expect("fell").0;
        let hang = falling - l.made;
        assert!((12..=50).contains(&hang), "hung {hang} steps");
        assert!(at - falling < 60, "fell {} steps", at - falling);
        // Gone 1.5 s after it landed, or past the walk's end.
        match l.gone {
            Some(g) => assert!((89..=95).contains(&(g - at)), "gone {} steps on", g - at),
            None => assert!(end - at < 95, "standing {} steps on", end - at),
        }
    }
    // Each landing burns the ground for half a second.
    assert!(fires.len() >= landed.len(), "{} fires", fires.len());
    for (made, gone) in fires.values() {
        if let Some(g) = gone {
            assert!((28..=34).contains(&(g - made)), "a fire {} steps", g - made);
        }
    }
    // One never down fell out of the level.
    for l in lives
        .iter()
        .filter(|l| l.landed.is_none() && end - l.made > 120)
    {
        assert!(l.last[1] < l.at[1] - 60.0, "hung up: {l:?}");
    }
    // Each first arrow lands at his feet as he stood, and hurts him there.
    let first: Vec<&&Life> = landed
        .iter()
        .copied()
        .filter(|l| (l.at[0] - stand.x).hypot(l.at[2] - stand.z) < 1.0)
        .collect();
    assert!(!first.is_empty(), "none at his feet");
    let hit = first
        .iter()
        .filter(|l| hurts.iter().any(|h| h.0 == l.landed.unwrap().0))
        .count();
    assert!(hit >= 1, "{hurts:?}");
    // Only an arrow landing by him hurts him, its 6 ft from his solid every
    // way: each hurt on a step an arrow came down within 2.5 m of his pivot,
    // none on a step when only arrows 3.5 m off and more did (read as the
    // vertical gap, every arrow down at his height hurt him).
    let off = |l: &&&Life| {
        let (s, d) = l.landed.unwrap();
        let p = him[&s];
        (s, (d[0] - p.x).hypot(d[2] - p.z))
    };
    for (step, ..) in &hurts {
        assert!(
            landed.iter().map(off).any(|(s, m)| s == *step && m < 2.5),
            "hurt at {step} with no arrow down by him: {hurts:?}"
        );
    }
    let far: Vec<u32> = landed
        .iter()
        .map(off)
        .filter(|&(s, m)| m > 3.5 && !landed.iter().map(off).any(|(t, n)| t == s && n <= 3.5))
        .map(|(s, _)| s)
        .collect();
    assert!(!far.is_empty(), "no arrow came down off him");
    for s in &far {
        assert!(
            !hurts.iter().any(|h| h.0 == *s),
            "hurt at {s} by an arrow off him: {hurts:?}"
        );
    }
    assert!(w.walked.stops.is_empty(), "{:#?}", w.walked.stops);
    println!("load at end: {}", load());
}

/// The life area on foot past its second bridge (openspec AS.183), leg by
/// leg as [`WAY`] spells its stretches: from the second bridge's far end
/// up the west island's ramp into the pocket behind its push blocks; the
/// second block east a span, the first north into its end, the second
/// north twice into its end, the two side by side across the gap between
/// the island's ledges; up the ramp, along the west ledge and over them
/// onto the third bridge's switch.
const LIFE_WEST_ISLAND: &str = "w 24 -58.5; w 14 -59; w 12 -57; w 12 -53.6; h 12 -53.5 8; push 30 -53.5 150; w 16.8 -54.4; h 16.8 -54.4 8; push 16.8 -30 150; w 16.8 -48.5; w 21.5 -48.5; w 25.5 -48.5; w 25.5 -57.5; w 21.35 -57.5; push 21.35 -30 150; w 21.35 -53.4; push 21.35 -30 150; w 25.5 -50; w 25.5 -57.5; w 14 -58.5; w 3 -58.5; w 3 -50; w 3 -44.5; w 12 -44.4; w 17 -44.4; w 21.5 -44.4; w 26.3 -43.5";

/// Over the third bridge onto the plateau, the bomb its spawner lays taken
/// and thrown at the long-range eyeball across the gap, which drops the
/// timed door below; off the plateau's edge, through the door and onto the
/// fourth bridge's switch. He waits 2 s by the spawner, which wakes only as
/// he comes (openspec AS.284: before it, headless 201's intro held him at
/// the world's origin and woke the plateau from there), for its bomb.
const LIFE_PLATEAU: &str = "w 27.5 -43.0; w 54.4 -43.3; w 60 -42; s 120; w 58 -40; m 12; w 62 -40; w 69 -39; w 70.6 -32; w 70.6 -25; w 68.76 -22.5";

/// Over the fourth bridge onto the strip, off its west edge into the valley
/// below, onto its jump pad and up to the ground before the wall.
const LIFE_VALLEY: &str = "w 64.8 -21.96; w 49.3 -21.1; w 40 -21; w 37 -10.4; w 30 -10.4; s 60; w 18.4 -16.3; s 120; w 10 -26; w 3 -27.6; h -6 -27.6 40";

/// A Giant's way out: through the wall his attack took, past the hat box
/// (asleep headless, the story save's to wake: the TV's run mashes it
/// open), to the teleporter's start.
const LIFE_GIANT_OUT: &str = "w -6 -28; w -9 -31.5; w -16 -31.5";

/// Anyone's way out on foot: up the ground's south end and off it onto the
/// west island's ledge, over the blocks onto the switch's ledge and off it,
/// back over the second bridge.
const LIFE_ON_FOOT_OUT: &str = "w 5 -30; w 5 -36; w 5 -40; w 5 -43; w 12 -44.4; w 17 -44.4; w 21.5 -44.4; w 26 -44.5; w 27 -48.5; w 30 -55; w 33.6 -57.2; w 55.4 -57.3; w 63 -60; w 70.5 -66";

/// Back over the first bridge from the island's landing, out of the area:
/// from its switch's ground down onto the level's way by Setup_002's door
/// (the life wall's plateau stands 5 m over the switch, a way in alone).
const LIFE_OVER_BRIDGE_1: &str = "w 70.5 -74; w 70.9 -81.5; w 70.96 -103; w 70.84 -111.06; w 72.5 -118; w 73.5 -126; w 76.2 -134.2";

/// Whether the vine bridge activator `act` has laid its bridge.
fn bridge_grown(w: &Walker, act: Handle) -> bool {
    w.run
        .vm
        .placement_of(act)
        .and_then(|id| w.run.vm.behaviour(id))
        .is_some_and(|b| b.starts_with('5'))
}

/// [`LIFE_WEST_ISLAND`] on: the life area from its second bridge's far end
/// to the ground before its wall, each puzzle as a kid plays it; each
/// bridge's activator laid and each leg's end where it should be.
fn life_area_on(w: &mut Walker) {
    let at = |w: &Walker| w.run.hero().pivot;
    let blocks = [
        w.run.placed("Push_Block_Template_1_c(1)").0,
        w.run.placed("Push_Block_Template_1_c(2)").0,
    ];
    assert!(w.stretch(LIFE_WEST_ISLAND), "the west island");
    for b in blocks {
        let a = w.run.world.actor(b).unwrap();
        let beh = w
            .run
            .vm
            .placement_of(b)
            .and_then(|id| w.run.vm.behaviour(id));
        println!("{}: at {} {beh:?}", w.run.world.name(b), a.position);
        assert_eq!(beh, Some("special - push block inactive"), "{}", a.position);
    }
    let act = w.run.placed("Activator_Template(3)").0;
    let start = w.run.steps;
    while !bridge_grown(w, act) {
        assert!(w.run.steps < start + 1500, "the third bridge never grew");
        w.rest(1);
    }
    println!(
        "the third bridge grown {} steps on, him at {}",
        w.run.steps - start,
        at(w)
    );
    w.rest(120);
    let door = w.run.placed("EyE_Timer_Door_Template(3)").0;
    let shut = w.run.world.actor(door).unwrap().position.y;
    assert!(w.stretch(LIFE_PLATEAU), "the plateau to the fourth switch");
    let dropped = w.run.world.actor(door).unwrap().position.y;
    println!("the door from {shut:.2} to {dropped:.2}, him at {}", at(w));
    assert!(dropped < shut - 5.0, "the door never dropped: {dropped}");
    let act = w.run.placed("Activator_Template(4)").0;
    let start = w.run.steps;
    while !bridge_grown(w, act) {
        assert!(w.run.steps < start + 1500, "the fourth bridge never grew");
        w.rest(1);
    }
    println!("the fourth bridge grown {} steps on", w.run.steps - start);
    w.rest(120);
    assert!(w.stretch(LIFE_VALLEY), "the valley and its jump pad");
    let end = at(w);
    println!("before the wall at {end}");
    assert!(end.y > 32.5 && end.x < 3.0, "not up before the wall: {end}");
}

/// His first attack every 7 steps at `wall` before him for at most 600
/// steps, as a kid mashes it: the step it was taken off, if it was.
fn strike(w: &mut Walker, wall: Handle) -> Option<u32> {
    for k in 0..600 {
        if w.run.world.removed(wall) {
            return Some(k);
        }
        w.step(Stick::new(0.0, 0.0), [k % 7 == 0, false, false, false]);
    }
    None
}

/// openspec AS.183: the life area on foot past its second bridge, a hero who
/// isn't a Giant (Eruptor in a Life hero's place: the area's own scripts
/// ask nothing of his element past its wall). Through the ambush: the
/// west island's push blocks pushed into their ends, the third bridge from
/// its switch on the ledge they reach, the plateau's bomb thrown at the
/// eyeball across the gap, the timed door below, the fourth bridge, the
/// valley and its jump pad; the wall before the hat box and the teleporter
/// a Giant's (it stands to his attacks), so his way out is on foot, off the
/// ground's south end onto the west island and back over the second and
/// first bridges.
#[test]
#[ignore = "reads the Giants dump"]
fn the_life_area_is_walked_on_past_its_second_bridge_and_out() {
    let mut w = past_the_ambush(None);
    life_area_on(&mut w);
    let wall = w.run.placed("Breakable_Stone_Wall_Castle_206(4)").0;
    assert_eq!(
        strike(&mut w, wall),
        None,
        "his attacks took a Giant's wall"
    );
    assert!(
        w.run.hero().pivot.x > 0.0,
        "past the wall: {}",
        w.run.hero().pivot
    );
    assert!(w.stretch(LIFE_ON_FOOT_OUT), "back to the second bridge");
    assert!(w.stretch(LIFE_OVER_BRIDGE_1), "over the first bridge");
    let end = w.run.hero().pivot;
    println!("out at {end}, {} top-ups", w.walked.topups.len());
    assert!(end.z < -133.0 && end.y < 29.0, "out on the way: {end}");
    assert!(w.walked.stops.is_empty(), "{:#?}", w.walked.stops);
}

/// openspec AS.183: the life area past its second bridge with Tree Rex,
/// the life Giant: as [`the_life_area_is_walked_on_past_its_second_bridge_and_out`]
/// to the wall, which his attacks take; past the hat box behind it onto the
/// teleporter's start, carried to its end by the first bridge and back
/// over it, out of the area.
#[test]
#[ignore = "reads the Giants dump"]
fn the_life_area_is_walked_on_past_its_second_bridge_by_a_giant() {
    let mut w = past_the_ambush(Some(TREE_REX));
    life_area_on(&mut w);
    let wall = w.run.placed("Breakable_Stone_Wall_Castle_206(4)").0;
    let struck = strike(&mut w, wall);
    println!("the wall taken {struck:?} steps into his attacks");
    assert!(struck.is_some(), "his attacks left the wall");
    assert!(w.stretch(LIFE_GIANT_OUT), "past the wall");
    let (_, start) = w.run.placed("TeleporterStart(1)");
    let (_, end_at) = w.run.placed("TeleporterEnd(1)");
    let mut taken = None;
    for _ in 0..600 {
        let s = w.toward([start.x, start.z], 1.0);
        w.step(s, [false; 4]);
        if w.run.hero().pivot.distance(start) > 30.0 {
            taken = Some(w.run.steps);
            break;
        }
    }
    w.rest(120);
    let landed = w.run.hero().pivot;
    println!("the teleporter: taken at {taken:?}, him at {landed}, its end at {end_at}");
    assert!(taken.is_some(), "left on its start: {landed}");
    assert!(
        (landed.x - end_at.x).hypot(landed.z - end_at.z) < 1.5,
        "by its end: {landed}"
    );
    assert!(w.stretch(LIFE_OVER_BRIDGE_1), "over the first bridge");
    let end = w.run.hero().pivot;
    println!("out at {end}, {} top-ups", w.walked.topups.len());
    assert!(end.z < -133.0 && end.y < 29.0, "out on the way: {end}");
    assert!(w.walked.stops.is_empty(), "{:#?}", w.walked.stops);
}

/// A run on level 201 with `character` joined in Eruptor's place, the life
/// island's ambush fought through and its second bridge crossed, him at its
/// far end: the first bridge grown from its switch past the life wall (his
/// way in), then onto the island, where its initializer wakes the battle,
/// and the three evil Stealth Elves fought as a kid fights them (the
/// nearest, his first attack every 20 steps within 5 m, as
/// [`its_life_islands_ambush_is_fought_and_opens_the_second_bridge`]); the
/// victory takes the initializer off and he walks onto the second switch,
/// whose bridge grows, and over it.
fn past_the_ambush(character: Option<Character>) -> Walker {
    use guac_motion::seam::Vec3;
    let mut w = fresh_as(character);
    let (_, pan) = w.run.placed("Pan_Activate");
    w.run.put(pan + Vec3::Y, 0.0);
    let first = w.run.placed("Activator_Template(1)").0;
    let start = w.run.steps;
    while !bridge_grown(&w, first) {
        assert!(w.run.steps < start + 1500, "the first bridge never grew");
        w.rest(1);
    }
    w.rest(120);
    let init = w.run.placement("Phase Director Initializer 201 Minion");
    let second = w.run.placed("Activator_Template(2)").0;
    let (_, switch) = w.run.placed("Pan_Activate(1)");
    w.run.put(Vec3::new(70.5, 30.0, -75.0), 0.0);
    w.rest(30);
    let (mut beaten, mut ended) = (0usize, None);
    for k in 0..9000u32 {
        let me = w.run.hero().pivot;
        let up: Vec<(Handle, Vec3)> = w
            .run
            .world
            .clones()
            .into_iter()
            .filter(|h| w.run.world.name(*h) == "026_StealthElf_Evil")
            .filter_map(|h| {
                w.run
                    .world
                    .actor(h)
                    .filter(|a| !a.removed)
                    .map(|a| (h, a.position))
            })
            .collect();
        beaten = beaten.max(
            up.iter()
                .filter(|(h, _)| foe_health(&w, *h).is_some_and(|hp| hp <= 0.0))
                .count(),
        );
        let target = up
            .iter()
            .filter(|(h, _)| foe_health(&w, *h).is_some_and(|hp| hp > 0.0))
            .min_by(|a, b| a.1.distance(me).total_cmp(&b.1.distance(me)))
            .map(|e| [e.1.x, e.1.z]);
        let (stick, attack) = match (k < 300, target) {
            (true, _) => (w.toward([70.12, -60.0], 1.0), false),
            (false, _) if ended.is_some() => (w.toward([switch.x, switch.z], 1.0), false),
            (false, Some(t)) => {
                let far = (t[0] - me.x).hypot(t[1] - me.z);
                (
                    w.toward(t, if far > 2.5 { 1.0 } else { 0.35 }),
                    far <= 5.0 && k.is_multiple_of(20),
                )
            }
            _ => (Stick::new(0.0, 0.0), false),
        };
        w.step(stick, [attack, false, false, false]);
        if ended.is_none() && w.run.vm.removed(init) {
            ended = Some(w.run.steps);
        }
        if bridge_grown(&w, second) {
            break;
        }
    }
    println!(
        "the ambush over at {ended:?}, the second bridge grown at {}, {} top-ups so far",
        w.run.steps,
        w.walked.topups.len()
    );
    assert!(ended.is_some(), "the ambush never ended");
    assert!(bridge_grown(&w, second), "the second bridge never grew");
    w.rest(120);
    assert!(
        w.stretch("w 61.5 -57.4; w 55.4 -57.3; w 33.6 -57.2"),
        "over the second bridge"
    );
    w
}

/// openspec AS.268: a placement's name checksum reads as the FNV-1a of its
/// name through `[system.object namer]`. Each vine-bridge activator files
/// its checksum in `Bridge_Checksums` at its first frame, so the four read
/// their names' hashes, all distinct and none 0 (they read 0 when the
/// namer's cell held nothing and the VM took the path for one through
/// nothing).
#[test]
#[ignore = "reads the Giants dump"]
fn each_bridge_activator_files_its_names_checksum() {
    use guac_motion::seam::Vec3;
    let mut w = fresh();
    let mut seen = Vec::new();
    for n in 1..=4 {
        let name = format!("Activator_Template({n})");
        // By each in turn, so it is awake and has run its first frame.
        let (_, at) = w.run.placed(&name);
        w.run.put(at + Vec3::new(0.0, 1.0, 5.0), 0.0);
        w.rest(60);
        let id = w.run.placement(&name);
        let filed = w
            .run
            .vm
            .local(id, "bridge checksum")
            .map(|v| w.run.vm.value(v));
        let want = guac_formats::fnv1a32(name.as_bytes()) as i32;
        assert_eq!(filed, Some(Value::Int(want)), "{name}");
        seen.push(want);
    }
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), 4, "each its own");
}

/// openspec AS.268's verify: the first vine bridge, grown, then left far
/// enough to put its activator to sleep and come back to: the activator
/// wakes at its start, finds its level-set entry by its name's checksum
/// (`Bridge_Checksums`, `Bridge_States`) and goes straight to the finished
/// platform (`6 - set final mesh`), never through `1 - activated` or `3 -
/// grow` again, with the platform standing. Before the checksum read as the
/// name's every wake filed a new entry of 0 and the bridge was gone (the
/// au-214-wake review's `bridge2-names0.log`). On the TV's rule and kept.
#[test]
#[ignore = "reads the Giants dump"]
fn a_woken_grown_bridges_activator_sets_its_finished_platform_with_no_growth() {
    use guac_motion::seam::Vec3;
    let mut w = fresh();
    let (_, pan) = w.run.placed("Pan_Activate");
    let (_, at) = w.run.placed("Activator_Template(1)");
    let id = w.run.placement("Activator_Template(1)");
    let behaviour = |w: &Walker| w.run.vm.behaviour(id).map(str::to_owned);
    w.run.put(pan + Vec3::new(0.0, 1.0, 0.0), 0.0);
    let start = w.run.steps;
    while !behaviour(&w).is_some_and(|b| b.starts_with('5')) {
        assert!(w.run.steps < start + 2400, "grown in {:?}", behaviour(&w));
        w.rest(1);
    }
    w.rest(120);
    let standing = |w: &Walker| {
        w.run
            .world
            .creature_bodies()
            .into_iter()
            .filter(|(h, _, _)| {
                w.run
                    .world
                    .actor(*h)
                    .and_then(|a| a.template)
                    .and_then(|t| w.run.world.template(t))
                    .is_some_and(|p| p.name == "NatureBridgePlatformCompleted")
            })
            .count()
    };
    assert_eq!(standing(&w), 1, "the grown bridge stands");
    let far = w
        .run
        .files
        .placed
        .iter()
        .filter(|p| p.obj.unit == LEVEL)
        .map(|p| Vec3::from_array(p.position))
        .max_by(|a, b| a.distance(at).total_cmp(&b.distance(at)))
        .unwrap();
    w.run.put(far + Vec3::new(0.0, 0.5, 0.0), 0.0);
    w.rest(200);
    assert!(w.run.vm.asleep(id), "left behind it sleeps");
    w.run.put(at + Vec3::new(0.0, 1.0, 5.0), 0.0);
    let mut seen: Vec<String> = Vec::new();
    let mut set_final = None;
    for k in 0..900u32 {
        w.rest(1);
        if let Some(b) = behaviour(&w)
            && seen.last() != Some(&b)
        {
            if b.starts_with('6') && set_final.is_none() {
                set_final = Some(k);
            }
            seen.push(b);
        }
    }
    println!(
        "the woken activator's behaviours: {seen:?}, platforms {}",
        standing(&w)
    );
    assert!(
        set_final.is_some(),
        "it sets the finished platform: {seen:?}"
    );
    assert!(
        !seen
            .iter()
            .any(|b| b.starts_with('1') && !b.starts_with("01") || b.starts_with('3')),
        "no growth again: {seen:?}"
    );
    assert_eq!(standing(&w), 1, "one finished platform stands: {seen:?}");
}

/// openspec AS.268: the name extractor names an object that isn't a
/// placement by the linked files' names (a text key, an enemy's type), so the
/// enemy intro's already-done marks and Combat's per-type tables key on the
/// name's hash. A text key the intro shows, an
/// enemy's definition and a placement each read their own name.
#[test]
#[ignore = "reads the Giants dump"]
fn the_name_extractor_names_a_text_key_and_a_placement_by_the_linked_files() {
    let w = fresh();
    let program = w.run.vm.program();
    for name in ["S2_Enemy_Chompy_Name", "S2_Enemy_LifeMage_Name"] {
        let obj = program
            .object_named(name)
            .unwrap_or_else(|| panic!("the files name {name}"));
        assert_eq!(
            w.run.world.name_of_value(Value::Object(obj)).as_deref(),
            Some(name)
        );
    }
    let (act, _) = w.run.placed("Activator_Template(1)");
    assert_eq!(
        w.run.world.name_of_value(Value::Entity(act)).as_deref(),
        Some("Activator_Template(1)")
    );
}

/// openspec AS.820: the arena's commander speaks with his mouth. His first
/// line plays on him once the waves start; through it the lips part's
/// stream weighs his face's shapes (two or more of them in turn), his posed
/// face moves off the pose his clips give him (his jaw, the one joint his
/// set tracks, and what hangs on it; nothing of his body past them), and
/// once the line ends no shape weighs. Stalls
/// fail it: no line within 6,000 steps of the arena.
#[test]
#[ignore = "reads the Giants dump"]
fn the_arenas_commander_moves_his_mouth_while_he_speaks() {
    println!("load at start: {}", load());
    let mouths = mouths_of("level_201");
    let skinned = skinned_models_of("level_201");
    let mut w = fresh();
    // into_the_arena's walk, its last rest left to the watch: his first
    // line starts in it.
    w.run
        .put(guac_motion::seam::Vec3::new(-175.8, 26.0, 22.2), 0.0);
    w.rest(30);
    assert!(w.stretch(
        "h -180.3 20.7 20; a 150; s 30; w -173.2 22.2; w -171.2 24.2; w -168.2 25.2; w -165.2 26.2; w -162.8 27.8; w -162.8 31.8; w -160.2 32.2; h -158.6 34.3 20; a 150; w -162.8 30.2; w -163.2 26.8; w -166.8 26.2; w -168.2 28.8; w -172.2 28.8; w -175.8 29.2; w -175.8 33.2; w -175.8 37.2; w -175.8 41.2; s 120; cs"
    ));
    let start = w.run.steps;
    // Each step he speaks: the step, the line, the shape weighed most, how
    // far his face's joints move off his unspoken pose.
    let mut said: Vec<(u32, Option<String>, Option<usize>, f32)> = Vec::new();
    let mut moved_joints: std::collections::BTreeSet<String> = Default::default();
    let mut ended = None;
    while ended.is_none() {
        assert!(
            w.run.steps < start + 6_000,
            "no line of his within 6,000 steps"
        );
        w.rest(1);
        let Some(h) = commander(&w) else { continue };
        let speaking = mouths.speaking(&w.run.world, h);
        match (&speaking, said.is_empty()) {
            (None, false) => ended = Some(w.run.steps),
            (None, true) => continue,
            _ => {}
        }
        let Some(sp) = speaking else { break };
        // A line already under way when the watch began is let go: the
        // next one is watched from its start.
        if said.is_empty() && sp.seconds > 0.1 {
            continue;
        }
        let a = w.run.world.actor(h).unwrap();
        let path = a
            .obj
            .or(a.template)
            .and_then(|o| w.run.world.template(o))
            .and_then(|p| p.model.clone())
            .unwrap();
        let face = mouths.face(&path).expect("his model has a face");
        let (_, model) = skinned.iter().find(|(p, _)| *p == path).unwrap();
        let idle = [(&model.idle, 0.5, 1.0)];
        let still = model.skeleton.blend_over(&idle, &[]);
        let mouth: Vec<_> = face.iter().zip(sp.weights.iter().copied()).collect();
        let spoken = model.skeleton.blend_over_mouth(&idle, &[], &mouth);
        // How far each joint turns (degrees) or slides (cm) off his
        // unspoken pose.
        let mut most = 0.0f32;
        for (j, (a, b)) in still.iter().zip(&spoken).enumerate() {
            let slide = (0..3)
                .map(|i| (a.translation[i] - b.translation[i]).abs())
                .fold(0.0, f32::max)
                * 100.0;
            let dot: f32 = (0..4).map(|i| a.rotation[i] * b.rotation[i]).sum();
            let turn = 2.0 * dot.abs().min(1.0).acos().to_degrees();
            let d = slide.max(turn);
            if d > 0.5 {
                moved_joints.insert(model.skeleton.joints[j].name.clone());
            }
            most = most.max(d);
        }
        said.push((w.run.steps, sp.line.clone(), sp.shape(), most));
    }
    let shapes: std::collections::BTreeSet<usize> = said.iter().filter_map(|s| s.2).collect();
    let moving = said.iter().filter(|s| s.3 > 0.5).count();
    println!(
        "his line {:?}: steps {}..{:?}, {} steps, shapes {shapes:?}, the face moved on {moving}, most {:.1}, joints {moved_joints:?}",
        said[0].1,
        said[0].0,
        ended,
        said.len(),
        said.iter().map(|s| s.3).fold(0.0, f32::max)
    );
    assert!(said.len() > 30, "a line of a second or more");
    assert!(shapes.len() >= 2, "{shapes:?}");
    assert!(moving * 2 > said.len(), "{moving} of {}", said.len());
    assert!(
        !moved_joints.is_empty() && moved_joints.len() < 20,
        "a face's joints, not his body: {moved_joints:?}"
    );
}

/// Cynder, the undead dragon whose breath is a lightning strike.
const CYNDER: Character = Character {
    archive: "character/032_cynder.bld",
    load_file: "032_Cynder",
    toy: 32,
};

/// Where her breath is aimed by the Chompy fight at the fence (openspec
/// AS.815): she stands at the first point facing the foe pinned at the
/// second, on level ground, up a slope and down one, 3.5 m and 8 m off.
const BREATH_CASES: [(&str, [f32; 3], [f32; 3]); 6] = [
    ("near, level", [104.3, 20.7, -166.4], [101.8, 20.7, -168.9]),
    ("near, up", [120.8, 15.1, -146.9], [122.1, 16.4, -143.7]),
    ("near, down", [104.3, 18.5, -149.9], [104.3, 17.3, -146.4]),
    ("far, level", [111.8, 20.7, -167.9], [111.8, 20.7, -175.9]),
    ("far, up", [101.3, 16.6, -143.9], [95.6, 19.4, -149.6]),
    ("far, down", [122.3, 12.0, -152.9], [128.0, 9.3, -158.6]),
];

/// openspec AS.815: Cynder's lightning breath lands up and down a slope
/// as on level ground. Her breath casts its rays from her centre point
/// and to its target's (`Calc - Get Actor Center Point`, which lifts each
/// reference's point over its actor); kept where she last stood, the ray
/// met the ground between and no hurt came, on every slope she'd moved to.
/// The setup's Chompy staged, pinned and its own script held (a target
/// that never bites her out of her breath), her first attack tapped six
/// times a case, each case after the one before as a kid moves between
/// them: every case hurts it on all six, and nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn cynders_breath_lands_up_and_down_a_slope_as_on_the_level() {
    use guac_motion::seam::Vec3;
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    const FOE: &str = "Enemy_Chompy(1)";
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL_201,
        Setup {
            character: Some(CYNDER),
            lightning: true,
            props: true,
            interface: true,
            posed_rigs: true,
            stage: Some(FOE),
            ..Setup::default()
        },
    );
    run.world.skip_cutscenes = true;
    let mut stops: Vec<String> = Vec::new();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let (foe, foe_at) = run.placed(FOE);
    let hp = |run: &Run| -> Option<f32> {
        let id = run.vm.placement_of(foe)?;
        let d = run.vm.local(id, "description").map(|v| run.vm.value(v))?;
        let c = run.vm.field(d, "creature info").map(|v| run.vm.value(v))?;
        run.vm.field(c, "hp").map(|v| run.vm.value(v))?.as_f32()
    };
    // Kept from going down for good, so every case meets it awake.
    let fill = |run: &mut Run| {
        if let Some(id) = run.vm.placement_of(foe)
            && let Some(d) = run.vm.local(id, "description").map(|v| run.vm.value(v))
            && let Some(c) = run.vm.field(d, "creature info").map(|v| run.vm.value(v))
        {
            run.vm.set_field(c, "hp", Value::Float(100_000.0));
        }
    };
    let mut woke = false;
    for _ in 0..200 {
        run.put(foe_at + Vec3::new(0.0, 0.0, 6.0), 180.0);
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
        if run.world.actor(foe).is_some_and(|a| a.active) && hp(&run).is_some() {
            woke = true;
            break;
        }
    }
    assert!(woke, "{FOE} woke by her");
    // Its own script held, so it stands as a target and never bites her
    // out of her breath: what's measured is her aim alone.
    assert!(run.vm.set_suspended(foe, true), "{FOE} held");
    // Two breaths at the first spot before any is counted: the first two
    // after the set-down miss on the level and the slopes alike (unread;
    // the probe's run of the same set-down landed them).
    let first = BREATH_CASES[0];
    for k in 0..80 {
        if k % 40 == 0 {
            run.put(Vec3::from_array(first.1), 0.0);
        }
        run.bench.pads[0] = Pad {
            stick: Stick::new(0.0, 0.0),
            actions: [k % 40 < 2, false, false, false],
            connected: true,
        };
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    let mut hits = Vec::new();
    for (label, me, at) in BREATH_CASES {
        // Each on the level's ground there, as a kid stands.
        let on_ground = |p: [f32; 3]| {
            let p = Vec3::from_array(p);
            let hit = guac_motion::ground::ray(
                &run.bench.world,
                p + Vec3::Y * 3.0,
                Vec3::NEG_Y,
                10.0,
                &[],
            )
            .expect("ground");
            Vec3::new(p.x, hit.point.y, p.z)
        };
        let (me, at) = (on_ground(me), on_ground(at));
        let facing = guacamole::script_engine::heading_of(at - me);
        fill(&mut run);
        let mut landed = 0;
        for k in 0..6 * 40 {
            if k % 40 == 0 {
                run.put(me, facing);
            }
            run.world.place(foe, at, (facing + 180.0) % 360.0);
            let before = hp(&run);
            run.bench.pads[0] = Pad {
                stick: Stick::new(0.0, 0.0),
                actions: [k % 40 < 2, false, false, false],
                connected: true,
            };
            stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
            if let (Some(a), Some(b)) = (before, hp(&run))
                && b < a
            {
                landed += 1;
                fill(&mut run);
            }
        }
        println!("{label}: {landed} of 6 landed");
        hits.push((label, landed));
    }
    println!("took {:.1?}, load at end: {}", started.elapsed(), load());
    assert!(stops.is_empty(), "{stops:#?}");
    for (label, landed) in hits {
        assert_eq!(landed, 6, "{label}");
    }
}

/// Flameslinger, the fire elf with the bow.
const FLAMESLINGER: Character = Character {
    archive: "character/011_fireelf.bld",
    load_file: "011_FireElf",
    toy: 11,
};

/// openspec AS.1081: Flameslinger's first button lands on a Chompy 3.5 m in
/// front of him on level ground. His arrow's heading is a null actor hung
/// on him that his script turns to his pick and reads back each step; read
/// as its written facing plus his own, it turned past the Chompy, clamped
/// to his facing's limit and let the arrow go about 205 degrees off, so
/// none of six landed. The setup's Chompy staged, woken and set back each
/// step at the near-level spot of Cynder's cases above (its own script
/// left running, as the census bench has it), him put there facing it
/// before each of six taps of his first button: each lands.
#[test]
#[ignore = "reads the Giants dump"]
fn flameslingers_arrow_lands_on_a_foe_in_front_of_him() {
    use guac_motion::seam::Vec3;
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    const FOE: &str = "Enemy_Chompy(1)";
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL_201,
        Setup {
            character: Some(FLAMESLINGER),
            props: true,
            interface: true,
            posed_rigs: true,
            stage: Some(FOE),
            ..Setup::default()
        },
    );
    run.world.skip_cutscenes = true;
    let mut stops: Vec<String> = Vec::new();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    // His arrival played out first, as the census bench settles him.
    for _ in 0..120 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    let (foe, foe_at) = run.placed(FOE);
    let hp = |run: &Run| -> Option<f32> {
        let id = run.vm.placement_of(foe)?;
        let d = run.vm.local(id, "description").map(|v| run.vm.value(v))?;
        let c = run.vm.field(d, "creature info").map(|v| run.vm.value(v))?;
        run.vm.field(c, "hp").map(|v| run.vm.value(v))?.as_f32()
    };
    let fill = |run: &mut Run| {
        if let Some(id) = run.vm.placement_of(foe)
            && let Some(d) = run.vm.local(id, "description").map(|v| run.vm.value(v))
            && let Some(c) = run.vm.field(d, "creature info").map(|v| run.vm.value(v))
        {
            run.vm.set_field(c, "hp", Value::Float(100_000.0));
        }
    };
    let mut woke = false;
    for _ in 0..200 {
        run.put(foe_at + Vec3::new(0.0, 0.0, 6.0), 180.0);
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
        if run.world.actor(foe).is_some_and(|a| a.active) && hp(&run).is_some() {
            woke = true;
            break;
        }
    }
    assert!(woke, "{FOE} woke by him");
    let (_, me, at) = BREATH_CASES[0];
    let on_ground = |run: &Run, p: [f32; 3]| {
        let p = Vec3::from_array(p);
        let hit =
            guac_motion::ground::ray(&run.bench.world, p + Vec3::Y * 3.0, Vec3::NEG_Y, 10.0, &[])
                .expect("ground");
        Vec3::new(p.x, hit.point.y, p.z)
    };
    let (me, at) = (on_ground(&run, me), on_ground(&run, at));
    let facing = guacamole::script_engine::heading_of(at - me);
    fill(&mut run);
    let mut landed = 0;
    for k in 0..6 * 40 {
        if k % 40 == 0 {
            run.put(me, facing);
        }
        run.world.place(foe, at, (facing + 180.0) % 360.0);
        let before = hp(&run);
        run.bench.pads[0] = Pad {
            stick: Stick::new(0.0, 0.0),
            actions: [k % 40 < 2, false, false, false],
            connected: true,
        };
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
        if let (Some(a), Some(b)) = (before, hp(&run))
            && b < a
        {
            landed += 1;
            fill(&mut run);
        }
    }
    println!(
        "{landed} of 6 landed; took {:.1?}, load at end: {}",
        started.elapsed(),
        load()
    );
    assert!(stops.is_empty(), "{stops:#?}");
    assert_eq!(landed, 6, "his arrows at a Chompy 3.5 m in front of him");
}

/// openspec AS.835: Cynder's breath at a foe in play on top of the bank by
/// the fence, from below it, where the as-aim review's TV run pressed 83
/// times for one kill, after breaths at the fight on the level as a kid
/// comes from one. Walked there by the stick her scripts keep her points
/// fresh, so AS.815's lift isn't what this turns on (taken out, 6 of 6
/// still; the set-down bench above holds it). The bench above sets her facing and holds its foe;
/// here the setup's Chompy is woken and left to its own script on the
/// bank's top (in its fight, not held; set back there before each breath,
/// as the TV's stood there), she walks below it by the stick and is turned
/// to it by the stick held at it, as a kid aims her: every breath hurts it.
/// (The review's driver turned her with a third of the stick, which the
/// stick's per-axis dead zone reads as a push along one axis alone: she
/// faced 285 degrees, 42 off the foe, and the breath's autoaim missed it,
/// as the original's would. A two-step tap misses too: her last breath's
/// aim turns her to a pot by the bank, and two steps don't turn her back.)
#[test]
#[ignore = "reads the Giants dump"]
fn cynders_breath_lands_on_a_foe_in_play_on_the_banks_top() {
    use guac_motion::seam::Vec3;
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    const FOE: &str = "Enemy_Chompy(1)";
    // The review's spot below the bank, the foe on its top, and a spot
    // down the slope she walks up from.
    let below = Vec3::new(121.19, 14.89, -147.35);
    let top = Vec3::new(117.24, 16.55, -141.37);
    let from = Vec3::new(122.3, 13.5, -149.6);
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL_201,
        Setup {
            character: Some(CYNDER),
            lightning: true,
            props: true,
            interface: true,
            posed_rigs: true,
            stage: Some(FOE),
            ..Setup::default()
        },
    );
    run.world.skip_cutscenes = true;
    let mut stops: Vec<String> = Vec::new();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    // Past the landing's hand-over, which sets him down where he lands.
    for _ in 0..150 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    let (foe, foe_at) = run.placed(FOE);
    let hp = |run: &Run| -> Option<f32> {
        let id = run.vm.placement_of(foe)?;
        let d = run.vm.local(id, "description").map(|v| run.vm.value(v))?;
        let c = run.vm.field(d, "creature info").map(|v| run.vm.value(v))?;
        run.vm.field(c, "hp").map(|v| run.vm.value(v))?.as_f32()
    };
    let fill = |run: &mut Run| {
        if let Some(id) = run.vm.placement_of(foe)
            && let Some(d) = run.vm.local(id, "description").map(|v| run.vm.value(v))
            && let Some(c) = run.vm.field(d, "creature info").map(|v| run.vm.value(v))
        {
            run.vm.set_field(c, "hp", Value::Float(100_000.0));
        }
    };
    let mut woke = false;
    for _ in 0..200 {
        run.put(foe_at + Vec3::new(0.0, 0.0, 6.0), 180.0);
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
        if run.world.actor(foe).is_some_and(|a| a.active) && hp(&run).is_some() {
            woke = true;
            break;
        }
    }
    assert!(woke, "{FOE} woke by her");
    let ground = |run: &Run, p: Vec3| {
        let hit = guac_motion::ground::ray(
            &run.bench.world,
            Vec3::new(p.x, p.y + 6.0, p.z),
            Vec3::NEG_Y,
            20.0,
            &[],
        )
        .expect("ground");
        Vec3::new(p.x, hit.point.y, p.z)
    };
    // Two breaths at the fight on the level first, as a kid comes from
    // one: her scripts' points were last set there.
    let level = BREATH_CASES[0].1;
    for k in 0..80 {
        if k == 0 {
            run.put(Vec3::from_array(level), 0.0);
        }
        run.bench.pads[0] = Pad {
            stick: Stick::new(0.0, 0.0),
            actions: [k % 40 < 2, false, false, false],
            connected: true,
        };
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.put(ground(&run, from), 0.0);
    // The stick at a heading across the ground for `steps` steps.
    let push = |run: &mut Run, heading: f32, steps: u32, stops: &mut Vec<String>| {
        for _ in 0..steps {
            let d = (heading - run.bench.view).to_radians();
            run.bench.pads[0] = Pad {
                stick: Stick::new(-d.sin(), d.cos()),
                actions: [false; 4],
                connected: true,
            };
            stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
        }
    };
    // Walked to the spot below the bank as a kid walks there.
    let walk_below = |run: &mut Run, stops: &mut Vec<String>| {
        for _ in 0..240 {
            let at = run.hero().pivot;
            let to = Vec3::new(below.x - at.x, 0.0, below.z - at.z);
            if to.length() < 0.3 {
                break;
            }
            push(run, guacamole::script_engine::heading_of(to), 1, stops);
        }
        let at = run.hero().pivot;
        assert!(
            Vec3::new(below.x - at.x, 0.0, below.z - at.z).length() < 0.6,
            "walked below the bank: {at}"
        );
    };
    let mut landed = 0;
    let mut behaviours = Vec::new();
    let mut over = Vec::new();
    for _ in 0..6 {
        fill(&mut run);
        // Back on the bank's top, as the TV's stood there, and her below
        // it (a nip knocks her off).
        assert!(run.world.place(foe, top, 0.0));
        walk_below(&mut run, &mut stops);
        over.push(run.world.actor(foe).map_or(0.0, |a| a.position.y) - run.hero().pivot.y);
        let me = run.hero().pivot;
        let f = run.world.actor(foe).map_or(top, |a| a.position);
        let bearing = guacamole::script_engine::heading_of(Vec3::new(f.x - me.x, 0.0, f.z - me.z));
        // The stick held at it until she faces it: a short tap doesn't
        // finish the turn from where her last breath's aim left her.
        let off =
            |run: &Run| ((run.hero().facing - bearing + 540.0).rem_euclid(360.0) - 180.0).abs();
        for _ in 0..15 {
            if off(&run) < 5.0 {
                break;
            }
            push(&mut run, bearing, 1, &mut stops);
        }
        assert!(
            off(&run) < 12.0,
            "turned to it: {:.1} degrees off",
            off(&run)
        );
        let before = hp(&run);
        let mut hurt = false;
        for k in 0..40 {
            run.bench.pads[0] = Pad {
                stick: Stick::new(0.0, 0.0),
                actions: [k < 2, false, false, false],
                connected: true,
            };
            stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
            if let (Some(a), Some(b)) = (before, hp(&run))
                && b < a
            {
                hurt = true;
            }
        }
        println!(
            "press: her {} facing {:.1}, bearing {bearing:.1}, it at {f}, hurt {hurt}",
            run.hero().pivot,
            run.hero().facing
        );
        landed += u32::from(hurt);
        behaviours.push(
            run.vm
                .placement_of(foe)
                .and_then(|i| run.vm.behaviour(i))
                .unwrap_or("-")
                .to_owned(),
        );
    }
    println!(
        "{landed} of 6 landed, it over her by {over:?} at each press ({behaviours:?}); took {:.1?}, load at end: {}",
        started.elapsed(),
        load()
    );
    assert!(stops.is_empty(), "{stops:#?}");
    assert!(
        behaviours
            .iter()
            .all(|b| b == "battle" || b.starts_with("attack")),
        "in its fight throughout: {behaviours:?}"
    );
    assert!(over.iter().all(|&h| h > 1.0), "above her: {over:?}");
    assert_eq!(landed, 6, "every breath hurts it");
}

/// openspec AS.891, AS.892: the crane's two push blocks landed by a kid's
/// pushes, then a hero walked across both tops and back. `Shutdown_zone_1`
/// by the practice pit brings both blocks in (2_b one step along its track,
/// on the spot behind 2_a), so the hero is set down there off the landing
/// pod rather than walked, then by the crane: 2_b pushed back north-west,
/// 2_a north-east into its pit, 2_b south-east from behind and north-east
/// three times, over 2_a into its own pit. Then Eruptor's sphere and Ninjini's
/// TV capsule (her solid, his scripts: their walkable-surface look-ahead is
/// 4 ft whoever walks) cross from the stone floor to the round platform and
/// back at full stick, and never drop under half speed once at speed: the
/// walkable-surface check asks each push block whether a short ray down
/// past the seam between them touches it, which the host answered "no" for
/// every target, stopping him dead at the seam.
#[test]
#[ignore = "reads the Giants dump"]
fn level_201s_crane_blocks_land_by_pushes_and_a_hero_crosses_them() {
    use guac_motion::seam::Vec3;
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    const A: &str = "Push_Block_Template_2_a";
    const B: &str = "Push_Block_Template_2_b";
    let behaviour = |w: &Walker, n: &str| {
        let (h, _) = w.run.placed(n);
        w.run
            .vm
            .placement_of(h)
            .and_then(|i| w.run.vm.behaviour(i))
            .unwrap_or("-")
            .to_owned()
    };
    let at = |w: &Walker, n: &str| {
        let (h, _) = w.run.placed(n);
        w.run.world.actor(h).map(|a| a.position).expect(n)
    };
    let mut w = fresh();
    assert!(w.stretch("w 157 -168; s 60"), "off the landing pod");
    w.run.put(Vec3::new(6.8, 40.0, -139.2), 90.0);
    assert!(w.stretch("w 10.8 -139.2; s 120"), "onto the shutdown zone");
    for n in [A, B] {
        assert_eq!(behaviour(&w, n), "1. wait for push", "{n} brought in");
    }
    w.run.put(Vec3::new(-74.8, 26.0, -128.7), 330.0);
    w.rest(30);
    let push = |w: &mut Walker, n: &str, heading: f32| {
        let from = at(w, n);
        let (s, c) = heading.to_radians().sin_cos();
        let ok = w.kid_push([from.x + 10.0 * s, from.z + 10.0 * c], n, 1);
        println!("{n} pushed at {heading}: {ok}, now at {}", at(w, n));
        w.rest(60);
        ok
    };
    assert!(push(&mut w, B, 330.0), "2_b back to its start");
    assert!(push(&mut w, A, 60.0), "2_a into its pit");
    // Round behind 2_b, then south-east: its one step that way.
    assert!(w.walk([-77.77, -120.57]), "behind 2_b");
    for _ in 0..240 {
        let stick = w.toward([-73.5, -127.9], 1.0);
        w.step(stick, [false; 4]);
    }
    w.rest(60);
    println!("{B} pushed south-east: now at {}", at(&w, B));
    for k in 0..3 {
        assert!(push(&mut w, B, 60.0), "2_b's push {k} north-east");
    }
    for (n, pit) in [
        (A, Vec3::new(-65.841, 20.685, -123.148)),
        (B, Vec3::new(-61.858, 20.685, -120.694)),
    ] {
        assert_eq!(behaviour(&w, n), "special - push block inactive", "{n}");
        assert!(at(&w, n).distance(pit) < 0.05, "{n} at {}", at(&w, n));
    }
    // The crossings: from the stone floor west, from the round platform east.
    let eruptor = *w.run.hero().solid();
    let ninjini = guac_motion::solid::SolidInfo {
        kind: guac_motion::solid::SolidKind::Capsule,
        offset: [0.0; 3],
        rotation: [0.0; 3],
        width: 14.0,
        height: 20.0,
        length: 3.0,
    }
    .havok([100.0; 3])
    .unwrap();
    for (who, solid) in [("eruptor", eruptor), ("ninjini", ninjini)] {
        w.run
            .bench
            .heroes
            .get_mut(&w.run.hero)
            .unwrap()
            .set_solid(solid);
        for (leg, from, heading, past) in [
            ("west", [-57.2f32, -118.2f32], 238.4f32, -70.7f32),
            ("east", [-71.5, -126.3], 58.4, -58.0),
        ] {
            w.run.put(Vec3::new(from[0], 26.0, from[1]), heading);
            w.rest(30);
            let mut last = w.run.hero().pivot;
            let (mut top, mut slowest, mut crossed) = (0.0f32, f32::MAX, None);
            for k in 0..300u32 {
                let d = (heading - w.run.bench.view).to_radians();
                w.step(Stick::new(-d.sin(), d.cos()), [false; 4]);
                let me = w.run.hero().pivot;
                let speed = (me.x - last.x).hypot(me.z - last.z) * 60.0;
                last = me;
                top = top.max(speed);
                if top > 5.0 {
                    slowest = slowest.min(speed);
                }
                let over = if leg == "west" {
                    me.x < past
                } else {
                    me.x > past
                };
                if over {
                    crossed = Some(k);
                    break;
                }
                // Stopped for good: no point holding on.
                if top > 5.0 && speed < 0.1 {
                    println!("{who} {leg}: stopped at {me} step {k}");
                    break;
                }
            }
            println!(
                "{who} {leg}: crossed at step {crossed:?}, top {top:.2} m/s, slowest at speed {slowest:.2} m/s, at {}",
                w.run.hero().pivot
            );
            assert!(crossed.is_some(), "{who} crosses {leg}");
            assert!(
                slowest > top / 2.0,
                "{who} {leg}: {slowest:.2} m/s of {top:.2}"
            );
        }
    }
    println!("took {:.1?}, load at end: {}", started.elapsed(), load());
}

/// openspec AS.1742, AS.1820: the landing pod stays landed through the
/// intro's hand-over from its landing to its grounded loop. Played to its
/// end with no input: from 10 steps before its landing
/// (`LandingPod_Landing.ma`, slot 9, 3.75 s) plays out until 60 steps into
/// its grounded loop (slot 10), no node
/// the pod's rig poses moves more than 0.2 m in a step. Between the two its
/// cutscene holds the landing's last frame (the stand-in `scene-hold`);
/// back at the model's idle the sail rose and the plank swung metres for
/// six steps.
#[test]
#[ignore = "reads the Giants dump"]
fn its_landing_pod_stays_landed_through_the_intros_hand_over() {
    println!("load at start: {}", load());
    let setup = Setup {
        interface: true,
        props: true,
        sounds: true,
        posed_rigs: true,
        ..Setup::default()
    };
    let (mut run, _) = run_on_level(Mode::Play, LEVEL_201, setup);
    // The pod the intro plays its clips on (a clone of the placement's).
    let slot_starts = |run: &Run, slot: u32| {
        run.world.sequences().iter().find_map(|s| {
            (run.world.name(s.actor) == "Landing_Pod"
                && run.world.clip_of(s).is_some_and(|c| c.1 == slot))
            .then_some(s.actor)
        })
    };
    let mut pod = None;
    let mut landing = None;
    let mut grounded = None;
    let mut out = None;
    let mut last: Option<Vec<guac_motion::seam::Vec3>> = None;
    let mut worst = (0.0f32, 0u32);
    for k in 0..3000u32 {
        run.bench.pads[0] = Pad {
            stick: Stick::new(0.0, 0.0),
            actions: [false; 4],
            connected: true,
        };
        if k == 2 {
            run.join().unwrap_or_else(|h| panic!("{h}"));
        }
        let stops = run.step_play().unwrap();
        assert!(stops.is_empty(), "{stops:?}");
        if landing.is_none()
            && let Some(p) = slot_starts(&run, 9)
        {
            landing = Some(run.steps);
            pod = Some(p);
        }
        if landing.is_some() && grounded.is_none() && slot_starts(&run, 10) == pod {
            grounded = Some(run.steps);
        }
        if out.is_none()
            && landing.is_some()
            && !run.world.sequences().iter().any(|s| {
                Some(s.actor) == pod && s.plays() && run.world.clip_of(s).is_some_and(|c| c.1 == 9)
            })
        {
            out = Some(run.steps);
        }
        let nodes: Option<Vec<guac_motion::seam::Vec3>> = pod
            .and_then(|p| run.world.nodes(p))
            .map(|n| n.iter().map(|p| p.at).collect());
        // From 10 steps before the landing plays out.
        if out.is_some() || landing.is_some_and(|l| run.steps + 10 >= l + 225) {
            if let (Some(a), Some(b)) = (&last, &nodes) {
                for (x, y) in a.iter().zip(b) {
                    let d = x.distance(*y);
                    if d > worst.0 {
                        worst = (d, run.steps);
                    }
                }
            }
            last = nodes;
        }
        if grounded.is_some_and(|g| run.steps >= g + 60) {
            break;
        }
    }
    println!(
        "landing from {landing:?}, played out {out:?}, grounded from {grounded:?}, the most a node moved in a step {:.3} m at {}",
        worst.0, worst.1
    );
    assert!(
        landing.is_some() && grounded.is_some(),
        "the landing and the grounded loop"
    );
    assert!(last.is_some(), "the pod's nodes posed");
    assert!(
        worst.0 < 0.2,
        "a pod node moved {:.3} m in a step at {}",
        worst.0,
        worst.1
    );
    println!("load at end: {}", load());
}
