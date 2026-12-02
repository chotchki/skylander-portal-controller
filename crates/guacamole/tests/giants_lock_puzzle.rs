//! A puzzle lock's board (openspec AS.1690), headless on hub stage 1 with
//! the game room's lock listed and the run playing lock puzzles, as a build
//! with `played-lock-puzzles` does. The board is read off the dump at run
//! time and solved there; nothing of it is in the tree. Ignored by default;
//! they read `GUAC_GIANTS_DUMP` (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_lock_puzzle -- --ignored --nocapture --test-threads=2`

use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;
use guac_script::{Handle, Mode};
use guacamole::lock_puzzle::{QUIT, WON};
use guacamole::lock_rules::Turn;
use guacamole::script_engine::Pad;

mod common;

use common::*;

const HUB: &str = "level_hub_2_stage_1";
const INTRO: &str = "CS_Intro_Controller";
const LOCK: &str = "PuzzleLock";
const DOOR: &str = "Door_Game_Room";
/// The lock's standing behaviour, its talk's, and its last.
const STANDS: &str = "1. manage external lock ";
const DESTROYED: &str = "5. destroy_lock";
/// The game room's door while it waits on the lock.
const WAITS: &str = "check for unlock";

/// A wait with no change for this many steps has stalled.
const STALL: u32 = 600;

fn behaviour(run: &Run, h: Handle) -> Option<String> {
    run.vm
        .placement_of(h)
        .and_then(|id| run.vm.behaviour(id))
        .map(str::to_owned)
}

fn pad(run: &mut Run, x: f32, actions: [bool; 4]) {
    run.bench.pads[0] = Pad {
        stick: Stick::new(x, 0.0),
        actions,
        connected: true,
    };
}

fn step(run: &mut Run, stops: &mut Vec<String>) {
    stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
}

/// Hub stage 1 joined past its intro, the lock listed and the run playing
/// lock puzzles; the hero set down by the lock.
fn by_the_lock(stops: &mut Vec<String>) -> Run {
    let setup = Setup {
        interface: true,
        props: true,
        sounds: true,
        placements: &[LOCK],
        ..Setup::default()
    };
    let (mut run, _) = run_on_level(Mode::Play, HUB, setup);
    run.world.lock_puzzles.play();
    for _ in 0..2 {
        step(&mut run, stops);
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let intro = run.placement(INTRO);
    while !run.vm.removed(intro) {
        assert!(run.steps < 3600, "the intro's end");
        step(&mut run, stops);
    }
    for _ in 0..60 {
        step(&mut run, stops);
    }
    let (_, at) = run.placed(LOCK);
    run.put(at + Vec3::new(0.0, 0.5, 6.0), 0.0);
    for _ in 0..10 {
        step(&mut run, stops);
    }
    run
}

/// The talk button pressed every 20 steps until the board is up.
fn talk_to_the_board(run: &mut Run, stops: &mut Vec<String>) {
    let lock = run.placed(LOCK).0;
    assert_eq!(behaviour(run, lock).as_deref(), Some(STANDS));
    for k in 0..STALL {
        pad(run, 0.0, [false, false, false, k % 20 == 0]);
        step(run, stops);
        if run
            .world
            .lock_puzzles
            .live
            .as_ref()
            .is_some_and(|l| l.puzzle.is_some() && l.lock == Some(lock))
        {
            pad(run, 0.0, [false; 4]);
            return;
        }
    }
    let live = run
        .world
        .lock_puzzles
        .live
        .as_ref()
        .map(|l| (l.lock, l.phase.clone(), l.puzzle.is_some()));
    panic!(
        "no board in {STALL} steps of talk: the lock {lock} {:?}, the board {live:?}",
        behaviour(run, lock)
    );
}

/// Steps with the pads at rest until `done`, failing on a stall.
fn until(run: &mut Run, stops: &mut Vec<String>, what: &str, done: impl Fn(&Run) -> bool) -> u32 {
    let from = run.steps;
    pad(run, 0.0, [false; 4]);
    while !done(run) {
        assert!(run.steps - from < STALL, "{what}: nothing in {STALL} steps");
        step(run, stops);
    }
    run.steps - from
}

/// The hero walks: a full stick held east moves him over a metre.
fn walks(run: &mut Run, stops: &mut Vec<String>) -> f32 {
    let from = run.hero().pivot;
    for _ in 0..60 {
        pad(run, 1.0, [false; 4]);
        step(run, stops);
    }
    pad(run, 0.0, [false; 4]);
    let to = run.hero().pivot;
    ((to.x - from.x).powi(2) + (to.z - from.z).powi(2)).sqrt()
}

/// The hub's lock talked to, its board solved by the fewest turns and each
/// turn posted as a full stick pushed for 8 steps and let go for 8, as a
/// pad does: the rating perfect, the end the lock reads 1, the lock's own
/// script bursting it, the game room's door off its wait, and the hero
/// back on his feet with his health read and his HUD shown, walking.
#[test]
#[ignore = "reads the Giants dump"]
fn the_hubs_lock_is_won_by_the_pad_and_opens_its_door() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = by_the_lock(&mut stops);
    let (lock, door) = (run.placed(LOCK).0, run.placed(DOOR).0);
    let health = run.health();
    assert!(health.is_some(), "his health before");
    talk_to_the_board(&mut run, &mut stops);
    let way = {
        let live = run.world.lock_puzzles.live.as_ref().unwrap();
        live.puzzle
            .as_ref()
            .unwrap()
            .solve()
            .expect("the board wins")
    };
    let counts = run
        .world
        .lock_puzzles
        .live
        .as_ref()
        .unwrap()
        .puzzle
        .as_ref()
        .unwrap()
        .board
        .counts;
    println!(
        "the board's fewest turns {} against perfect {}",
        way.len(),
        counts[0]
    );
    assert!(
        way.len() as u32 <= counts[0],
        "the fewest turns rate perfect"
    );
    let at = run.hero().pivot;
    for t in &way {
        let x = if *t == Turn::Right { 1.0 } else { -1.0 };
        for _ in 0..8 {
            pad(&mut run, x, [false; 4]);
            step(&mut run, &mut stops);
        }
        for _ in 0..8 {
            pad(&mut run, 0.0, [false; 4]);
            step(&mut run, &mut stops);
        }
    }
    let p = run
        .world
        .lock_puzzles
        .live
        .as_ref()
        .unwrap()
        .puzzle
        .clone()
        .unwrap();
    assert_eq!(p.turns as usize, way.len(), "one turn a push");
    assert_eq!(
        run.world.lock_puzzles.rating(),
        Some(guacamole::lock_rules::Rating::Perfect)
    );
    let moved = run.hero().pivot - at;
    assert!(moved.length() < 0.05, "the board holds him: {moved:?}");
    let told = until(&mut run, &mut stops, "the win told", |r| {
        !r.world.lock_puzzles.ends.is_empty()
    });
    assert_eq!(run.world.lock_puzzles.ends, vec![WON]);
    println!("told {told} steps after the last turn");
    let burst = until(&mut run, &mut stops, "the lock's burst", |r| {
        behaviour(r, lock).as_deref() == Some(DESTROYED) || r.vm.removed(r.placement(LOCK))
    });
    println!(
        "the lock bursts {burst} steps on; the door {:?}",
        behaviour(&run, door)
    );
    let opened = until(&mut run, &mut stops, "the door off its wait", |r| {
        behaviour(r, door).as_deref() != Some(WAITS)
    });
    println!("the door {:?} {opened} steps on", behaviour(&run, door));
    for _ in 0..120 {
        step(&mut run, &mut stops);
    }
    assert!(run.health().is_some(), "his health read after");
    assert!(
        !guacamole::scripts::player_hud_hidden(&run.vm),
        "the HUD shown again as the board ends"
    );
    let walked = walks(&mut run, &mut stops);
    println!("walked {walked:.2} m");
    assert!(walked > 1.0, "he walks");
    assert!(stops.is_empty(), "{stops:#?}");
    println!(
        "{:.1} s, {} steps, load at end: {}",
        started.elapsed().as_secs_f64(),
        run.steps,
        load()
    );
}

/// The board backed out of: the end the lock reads 99, the lock standing
/// again with its talk back, the door still waiting, the hero walking.
#[test]
#[ignore = "reads the Giants dump"]
fn the_hubs_lock_quit_stands_again_and_he_walks_away() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = by_the_lock(&mut stops);
    let (lock, door) = (run.placed(LOCK).0, run.placed(DOOR).0);
    talk_to_the_board(&mut run, &mut stops);
    // One turn, then back.
    for _ in 0..8 {
        pad(&mut run, 1.0, [false; 4]);
        step(&mut run, &mut stops);
    }
    for _ in 0..8 {
        pad(&mut run, 0.0, [false; 4]);
        step(&mut run, &mut stops);
    }
    for _ in 0..4 {
        pad(&mut run, 0.0, [false, false, true, false]);
        step(&mut run, &mut stops);
    }
    let told = until(&mut run, &mut stops, "the quit told", |r| {
        !r.world.lock_puzzles.ends.is_empty()
    });
    assert_eq!(run.world.lock_puzzles.ends, vec![QUIT]);
    let back = until(&mut run, &mut stops, "the lock standing again", |r| {
        behaviour(r, lock).as_deref() == Some(STANDS)
    });
    println!("told in {told}, standing {back} steps on");
    for _ in 0..120 {
        step(&mut run, &mut stops);
    }
    assert!(!run.vm.removed(run.placement(LOCK)));
    assert_eq!(behaviour(&run, door).as_deref(), Some(WAITS));
    assert!(run.health().is_some(), "his health read");
    assert!(
        !guacamole::scripts::player_hud_hidden(&run.vm),
        "the HUD shown again as the board quits"
    );
    assert!(!run.world.lock_puzzles.holds());
    let walked = walks(&mut run, &mut stops);
    println!("walked {walked:.2} m");
    assert!(walked > 1.0, "he walks away");
    assert!(stops.is_empty(), "{stops:#?}");
    println!(
        "{:.1} s, {} steps, load at end: {}",
        started.elapsed().as_secs_f64(),
        run.steps,
        load()
    );
}

/// Back pressed the moment the board is up, while the lock still pulls its
/// camera in (it takes the control it waits on some 70 steps later): the
/// quit is told only once it has, so the lock stands again with its talk
/// back instead of waiting in `2. pull_camera_in` for good (the review of
/// AS.1690, AS.1710).
#[test]
#[ignore = "reads the Giants dump"]
fn the_hubs_lock_quit_at_once_stands_again() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = by_the_lock(&mut stops);
    let lock = run.placed(LOCK).0;
    talk_to_the_board(&mut run, &mut stops);
    assert_ne!(
        behaviour(&run, lock).as_deref(),
        Some("3. wait till game complete"),
        "the lock still pulling in as the board comes up"
    );
    // One frame let go after the talk, then back.
    step(&mut run, &mut stops);
    for _ in 0..4 {
        pad(&mut run, 0.0, [false, false, true, false]);
        step(&mut run, &mut stops);
    }
    let told = until(&mut run, &mut stops, "the quit told", |r| {
        !r.world.lock_puzzles.ends.is_empty()
    });
    assert_eq!(run.world.lock_puzzles.ends, vec![QUIT]);
    let back = until(&mut run, &mut stops, "the lock standing again", |r| {
        behaviour(r, lock).as_deref() == Some(STANDS)
    });
    println!("told in {told}, standing {back} steps on");
    assert!(!run.world.lock_puzzles.holds());
    assert!(run.health().is_some(), "his health read");
    assert!(
        !guacamole::scripts::player_hud_hidden(&run.vm),
        "the HUD shown"
    );
    let walked = walks(&mut run, &mut stops);
    assert!(walked > 1.0, "he walks away: {walked:.2} m");
    assert!(stops.is_empty(), "{stops:#?}");
    println!(
        "{:.1} s, {} steps, load at end: {}",
        started.elapsed().as_secs_f64(),
        run.steps,
        load()
    );
}
