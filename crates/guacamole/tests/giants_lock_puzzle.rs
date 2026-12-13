//! A puzzle lock's board (openspec AS.1690), headless on hub stage 1 with
//! the game room's lock listed and the run playing lock puzzles, as a build
//! with `played-lock-puzzles` does. The board is read off the dump at run
//! time and solved there; nothing of it is in the tree. Ignored by default;
//! they read `GUAC_GIANTS_DUMP` (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_lock_puzzle -- --ignored --nocapture --test-threads=2`

use guac_motion::seam::Vec3;
use guac_motion::stick::{DEAD_ZONE, Stick};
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

/// openspec AS.2880: a board opens by the talk button alone. By the hub's
/// lock, attack mashed (pressed 4 steps in 8) for 600 steps opens no board;
/// the talk button then does.
#[test]
#[ignore = "reads the Giants dump"]
fn the_hubs_lock_opens_by_the_talk_button_and_never_by_attack() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = by_the_lock(&mut stops);
    let mut up = 0;
    for k in 0..600u32 {
        pad(&mut run, 0.0, [k % 8 < 4, false, false, false]);
        step(&mut run, &mut stops);
        up += u32::from(run.world.lock_puzzles.live.is_some());
    }
    println!("a board up {up} of 600 mashed steps");
    assert_eq!(up, 0, "no board while attack is mashed");
    talk_to_the_board(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// openspec AS.2880 with AS.1681: his figure swapped for Tree Rex with the
/// hub's board up keeps the board, Tree Rex its player and shielded; the
/// figure swapped off gets his own `invulnerable` back as Tree Rex's shield
/// goes up; back quits it, Tree Rex's is given back and a hit lands on him.
#[test]
#[ignore = "reads the Giants dump"]
fn a_figure_swapped_with_the_hubs_board_up_gives_the_first_his_own_back() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let setup = Setup {
        interface: true,
        props: true,
        sounds: true,
        placements: &[LOCK],
        spare: Some(TREE_REX),
        ..Setup::default()
    };
    let (mut run, _) = run_on_level(Mode::Play, HUB, setup);
    run.world.lock_puzzles.play();
    for _ in 0..2 {
        step(&mut run, &mut stops);
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let intro = run.placement(INTRO);
    while !run.vm.removed(intro) {
        assert!(run.steps < 3600, "the intro's end");
        step(&mut run, &mut stops);
    }
    for _ in 0..60 {
        step(&mut run, &mut stops);
    }
    let (_, at) = run.placed(LOCK);
    run.put(at + Vec3::new(0.0, 0.5, 6.0), 0.0);
    for _ in 0..10 {
        step(&mut run, &mut stops);
    }
    talk_to_the_board(&mut run, &mut stops);
    until(&mut run, &mut stops, "the board's hold", |r| {
        r.world.lock_puzzles.shielded.is_some()
    });
    let (first, before) = run.world.lock_puzzles.shielded.unwrap();
    assert_eq!(before.as_i32(), Some(0), "his own before the board");
    for _ in 0..100 {
        step(&mut run, &mut stops);
    }
    run.swap_to().unwrap_or_else(|h| panic!("{h}"));
    until(&mut run, &mut stops, "Tree Rex shielded", |r| {
        r.world.lock_puzzles.player_held
            && r.world.lock_puzzles.player == r.minion.and_then(|m| r.vm.handle_of(m))
    });
    let kept = |run: &Run| {
        run.vm
            .field(first, "invulnerable")
            .and_then(|v| run.vm.value(v).as_i32())
    };
    println!(
        "Tree Rex's {:?}, the first figure's {:?}",
        invulnerable(&run),
        kept(&run)
    );
    assert_eq!(invulnerable(&run), Some(1), "Tree Rex shielded");
    assert_eq!(kept(&run), Some(0), "the first figure's own given back");
    for _ in 0..60 {
        step(&mut run, &mut stops);
    }
    run.world
        .lock_puzzles
        .press(guacamole::lock_puzzle::Press::Back);
    until(&mut run, &mut stops, "the board quit", |r| {
        r.world.lock_puzzles.live.is_none()
    });
    for _ in 0..30 {
        step(&mut run, &mut stops);
    }
    assert_eq!(run.world.lock_puzzles.ends, vec![QUIT]);
    assert_eq!(invulnerable(&run), Some(0), "Tree Rex's given back");
    assert_eq!(kept(&run), Some(0), "the first figure's still his own");
    let hp = run.health().unwrap_or(0.0);
    scripted_hit(&mut run, LOCK, 10.0);
    assert_eq!(hp - run.health().unwrap_or(0.0), 10.0, "a hit lands after");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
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
    // openspec AS.2880: given back on the step the win is told; the lock's
    // burst clears it again later, so a read after can't tell.
    assert_eq!(
        invulnerable(&run),
        Some(0),
        "his own given back as the win's told"
    );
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
    // openspec AS.2880: the win gives his shield back, and a hit lands.
    assert_eq!(
        invulnerable(&run),
        Some(0),
        "his shield given back at the win"
    );
    let before = run.health().unwrap_or(0.0);
    scripted_hit(&mut run, LOCK, 10.0);
    assert_eq!(
        before - run.health().unwrap_or(0.0),
        10.0,
        "a hit lands after the win"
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

/// The stick that pushes him along `heading` against the view (full past
/// the dead zone on each axis it uses).
fn stick_for(view: f32, heading: f32) -> Stick {
    let d = (heading - view).to_radians();
    let raw = |a: f32| {
        if a.abs() < 1e-4 {
            0.0
        } else {
            a.signum() * (DEAD_ZONE + (1.0 - DEAD_ZONE) * a.abs())
        }
    };
    Stick::new(raw(-d.sin()), raw(d.cos()))
}

/// Him walked straight north (into the game room's doorway) for `steps`:
/// whether the room's interior took him in (its teleport carries him far
/// off the deck) and the furthest north he got on the deck.
fn walk_north(run: &mut Run, stops: &mut Vec<String>, steps: u32) -> (bool, f32) {
    let mut north = f32::MAX;
    let mut inside = false;
    for _ in 0..steps {
        let stick = stick_for(run.bench.view, 180.0);
        run.bench.pads[0] = Pad {
            stick,
            actions: [false; 4],
            connected: true,
        };
        step(run, stops);
        let me = run.hero().pivot;
        inside |= me.x < -200.0;
        if !inside {
            north = north.min(me.z);
        }
    }
    pad(run, 0.0, [false; 4]);
    (inside, north)
}

/// The game room's doorway: z of `Door_Game_Room`'s place.
const DOORWAY_Z: f32 = -163.84;

/// openspec AS.1697: with the lock listed (its startup making its own
/// collision a sphere that meets no actors but stays a surface) a hero
/// walked north at the doorway for 600 steps is held short of it, the
/// lock untouched and again after a quit; after a win he walks in.
#[test]
#[ignore = "reads the Giants dump"]
fn the_hubs_doorway_holds_at_a_standing_and_a_quit_lock_and_opens_on_a_win() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = by_the_lock(&mut stops);
    let (lock, door) = (run.placed(LOCK).0, run.placed(DOOR).0);
    let from = run.hero().pivot;
    let (inside, north) = walk_north(&mut run, &mut stops, 600);
    println!("standing lock: held at z {north:.2}, inside {inside}");
    assert!(
        !inside && north > DOORWAY_Z + 1.0,
        "held at the standing lock: {north}"
    );
    // Back to the talk's place, the board quit after a turn.
    run.put(from, 0.0);
    for _ in 0..10 {
        step(&mut run, &mut stops);
    }
    talk_to_the_board(&mut run, &mut stops);
    for x in [1.0, 0.0] {
        for _ in 0..8 {
            pad(&mut run, x, [false; 4]);
            step(&mut run, &mut stops);
        }
    }
    for _ in 0..4 {
        pad(&mut run, 0.0, [false, false, true, false]);
        step(&mut run, &mut stops);
    }
    until(&mut run, &mut stops, "the lock standing again", |r| {
        r.world.lock_puzzles.ends == [QUIT] && behaviour(r, lock).as_deref() == Some(STANDS)
    });
    let (inside, north) = walk_north(&mut run, &mut stops, 600);
    println!("quit lock: held at z {north:.2}, inside {inside}");
    assert!(
        !inside && north > DOORWAY_Z + 1.0,
        "held at the quit lock: {north}"
    );
    assert_eq!(behaviour(&run, door).as_deref(), Some(WAITS));
    // Won: the lock gone, in he walks.
    run.put(from, 0.0);
    for _ in 0..10 {
        step(&mut run, &mut stops);
    }
    talk_to_the_board(&mut run, &mut stops);
    let way = run
        .world
        .lock_puzzles
        .live
        .as_ref()
        .unwrap()
        .puzzle
        .as_ref()
        .unwrap()
        .solve()
        .unwrap();
    for t in &way {
        let x = if *t == Turn::Right { 1.0 } else { -1.0 };
        for x in [x, 0.0] {
            for _ in 0..8 {
                pad(&mut run, x, [false; 4]);
                step(&mut run, &mut stops);
            }
        }
    }
    until(&mut run, &mut stops, "the door off its wait", |r| {
        behaviour(r, door).as_deref() != Some(WAITS) && r.vm.removed(r.placement(LOCK))
    });
    let (inside, _) = walk_north(&mut run, &mut stops, 600);
    println!("won: inside {inside}");
    assert!(inside, "in he walks once the lock is gone");
    assert!(stops.is_empty(), "{stops:#?}");
    println!(
        "{:.1} s, {} steps, load at end: {}",
        started.elapsed().as_secs_f64(),
        run.steps,
        load()
    );
}

fn global_of(run: &Run, name: &str) -> Option<guac_script::Value> {
    let g = run.vm.program().global_named(name)?;
    run.vm.global_peek(g).map(|v| run.vm.value(v))
}

/// openspec AS.1692, AS.1714: every lock board the disc's levels define,
/// read at run time (its text never kept): a board holding belts or a
/// danger ball is refused for them; every other one the rules solve, in no
/// more turns than its own perfect count; and every listed lock's level
/// holds only boards that play. Names and counts printed, nothing else.
#[test]
#[ignore = "reads the Giants dump"]
fn every_board_on_the_disc_is_refused_for_its_pieces_or_solved_within_its_count() {
    use guacamole::lock_puzzle::{LISTED, cells_of};
    use guacamole::lock_rules::{Board, Puzzle, Refused};
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let levels = [
        "level_hub_2_stage_1",
        "level_201",
        "level_203_the_machine",
        "level_204_choices",
        "level_206",
        "level_209_giantrobot",
        "level_210_thevillage",
        "level_036_haunted_expansion",
    ];
    let (mut played, mut refused) = (0, 0);
    for level in levels {
        let setup = Setup {
            interface: true,
            ..Setup::default()
        };
        let (mut run, _) = run_on_level(Mode::Play, level, setup);
        for _ in 0..2 {
            let _ = run.step_play();
        }
        let _ = run.join();
        let count = |run: &Run| {
            global_of(run, "PuzzleSetupData")
                .and_then(|s| run.vm.set(s).map(|s| s.len()))
                .unwrap_or(0)
        };
        for _ in 0..600 {
            if count(&run) > 0 {
                break;
            }
            let _ = run.step_play();
        }
        let set = global_of(&run, "PuzzleSetupData").expect("the level's boards");
        let boards: Vec<guac_script::Value> =
            run.vm.set(set).map(|s| s.to_vec()).unwrap_or_default();
        assert!(!boards.is_empty(), "{level}: no boards");
        for it in boards {
            let f = |n: &str| run.vm.field(it, n).map(|v| run.vm.value(v));
            let int = |n: &str| f(n).and_then(|v| v.as_i32()).unwrap_or(0).max(0) as u32;
            let s = f("puzzle string");
            let name = match s {
                Some(guac_script::Value::Object(o)) => {
                    run.vm.program().name_of(o).map(str::to_owned)
                }
                _ => None,
            }
            .unwrap_or_default();
            let text = s
                .and_then(|s| run.world.text_of(s))
                .expect("the board's text");
            let danger = f("danger ball start loc").and_then(cells_of);
            let counts = [
                int("perfect score"),
                int("excellent score"),
                int("good score"),
            ];
            let board = Board::parse(
                &text,
                f("size").and_then(cells_of).expect("size"),
                f("start location").and_then(cells_of).expect("start"),
                danger,
                counts,
            );
            let belts = text
                .chars()
                .any(|c| matches!(c, '<' | '>' | '^' | 'v' | 'V'));
            let has_danger = danger.is_some_and(|d| d != (-1, -1));
            match board {
                Err(Refused::DangerBall) => {
                    assert!(has_danger, "{level} {name}");
                    refused += 1;
                    println!("{level} {name}: refused, a danger ball");
                }
                Err(Refused::Piece(c)) => {
                    assert!(
                        belts && matches!(c, '<' | '>' | '^' | 'v' | 'V'),
                        "{level} {name}: {c:?}"
                    );
                    refused += 1;
                    println!("{level} {name}: refused, belts");
                }
                Err(e) => panic!("{level} {name}: {e:?}"),
                Ok(b) => {
                    assert!(!belts && !has_danger, "{level} {name}");
                    let fewest = Puzzle::new(b).solve().expect("it wins").len() as u32;
                    println!("{level} {name}: fewest {fewest}, perfect {}", counts[0]);
                    assert!(
                        fewest <= counts[0],
                        "{level} {name}: {fewest} over {}",
                        counts[0]
                    );
                    played += 1;
                }
            }
            if LISTED.iter().any(|(l, _)| *l == level) {
                assert!(
                    !belts && !has_danger,
                    "a listed lock's level holds a board that plays: {name}"
                );
            }
        }
    }
    println!(
        "{played} played, {refused} refused; {:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
    assert_eq!((played, refused), (14, 12));
}
