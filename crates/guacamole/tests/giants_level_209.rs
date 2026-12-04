//! Level 209 (openspec AS.1801, AS.1802), headless with guacamole's host on
//! the TV's listing for the level: Eruptor joined at its start, its opening
//! played to its end or skipped as a player skips it, then the first war
//! machine ride by his pad alone, no put. Ignored by default; they read
//! `GUAC_GIANTS_DUMP` (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_level_209 -- --ignored --nocapture`
//!
//! No recording of 209 exists: every step is the level's own scripts.

use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;
use guac_script::{Mode, Value};
use guacamole::script_engine::{Pad, PadRest};
use guacamole::turret;

mod common;

use common::*;

const LEVEL_209: &str = "level_209_giantrobot";

/// The first ride's war machine.
const MACHINE: &str = "PandoranWarMachine_Base(1)";

/// Where the first ride sets him down: `_Init_Temp(1)`'s first waypoint,
/// the first area's restart point.
const AREA_1: Vec3 = Vec3::new(126.588, 19.855, 748.710);

/// The two copters that hover and fight the machine until shot down.
const FIGHTERS: [&str; 2] = ["Enemy_Copter(13)", "Enemy_Copter(15)"];

/// The machine's shot: the common turret's fire projectile, its game's
/// attack (`New Turret - Attack`).
const SHOT: &str = "New_Turret_Projectile_Fire";

/// Steps a ride may stand with the machine unmoved before it counts as a
/// stall (10 s), once its turret is active.
const STALL: u32 = 600;

fn setup() -> Setup {
    Setup {
        interface: true,
        props: true,
        sounds: true,
        posed_rigs: true,
        static_nodes: true,
        ..Setup::default()
    }
}

fn step(run: &mut Run, stops: &mut Vec<String>, stick: Stick, right: Stick, actions: [bool; 4]) {
    run.bench.pads[0] = Pad {
        stick,
        actions,
        connected: true,
    };
    run.bench.rest[0] = PadRest {
        right,
        ..PadRest::default()
    };
    stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
}

fn still(run: &mut Run, stops: &mut Vec<String>, actions: [bool; 4]) {
    let c = Stick::new(0.0, 0.0);
    step(run, stops, c, c, actions);
}

/// The run joined at its start, its opening held until the join lets it go.
fn joined_209(stops: &mut Vec<String>) -> Run {
    let (mut run, _) = run_on_level(Mode::Play, LEVEL_209, setup());
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    run
}

/// A placement's behaviour now: `removed`, `asleep`, or its own.
fn behaviour(run: &Run, name: &str) -> String {
    let h = run.placed(name).0;
    match run.vm.placement_of(h) {
        None => "-".to_owned(),
        Some(id) if run.vm.removed(id) => "removed".to_owned(),
        Some(id) if run.vm.asleep(id) => "asleep".to_owned(),
        Some(id) => run.vm.behaviour(id).unwrap_or("?").to_ascii_lowercase(),
    }
}

fn global(run: &Run, name: &str) -> Option<Value> {
    let g = run.vm.program().global_named(name)?;
    run.vm.global_peek(g).map(|v| run.vm.value(v))
}

/// The machine's torso, the actor the right stick turns.
fn torso(run: &Run) -> Option<(Vec3, f32)> {
    let id = run.placement(MACHINE);
    let Value::Entity(t) = run.vm.value(run.vm.local(id, "torsoref")?) else {
        return None;
    };
    run.world.actor(t).map(|a| (a.position, a.angles.facing))
}

/// The opening played (`skip` taps △ through it, as a player skips it):
/// its scene ran, and it hands him to the first machine, hung on it. The
/// step it ended.
fn opening(run: &mut Run, stops: &mut Vec<String>, skip: bool) -> u32 {
    let mut played = false;
    for k in 0..4000u32 {
        still(run, stops, [false, false, false, skip && k % 20 == 10]);
        let scene = cutscene_name(run);
        if scene.as_deref() == Some("209_OpeningIGC") {
            played = true;
        }
        if played && scene.is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
    }
    assert!(played, "the opening's scene ran");
    let ended = run.steps;
    assert!(
        run.vm.removed(run.placement("OpeningIGC_Controller")),
        "the opening's controller off"
    );
    for _ in 0..60 {
        still(run, stops, [false; 4]);
    }
    assert!(run.hero().hung, "in the machine: {}", run.hero().pivot);
    let (at, _) = torso(run).expect("the machine's torso");
    let me = run.hero().pivot;
    assert!(
        Vec3::new(me.x - at.x, 0.0, me.z - at.z).length() < 6.0,
        "on the torso: {me} against {at}"
    );
    ended
}

/// The machine's turret calibrated by the left stick onto its circle, as
/// level 214's turrets are, to its game.
fn calibrate(run: &mut Run, stops: &mut Vec<String>) {
    let c = Stick::new(0.0, 0.0);
    for _ in 0..1200 {
        let Some(v) = turret::view(&run.vm, &run.world) else {
            still(run, stops, [false; 4]);
            continue;
        };
        if v.state.ends_with("State - Active") {
            return;
        }
        let s = match (v.calibration, v.pointer) {
            (Some(at), Some(p)) => Stick::new(
                ((at[0] - p[0]) / 40.0).clamp(-1.0, 1.0),
                (-(at[1] - p[1]) / 40.0).clamp(-1.0, 1.0),
            ),
            _ => c,
        };
        step(run, stops, s, c, [false; 4]);
    }
    panic!(
        "the turret never active: {:?}",
        turret::view(&run.vm, &run.world)
    );
}

/// The right stick toward the nearest fighter awake within 200 m of the
/// torso: pushed right turns it right.
fn aim(run: &Run) -> Option<Stick> {
    let (from, facing) = torso(run)?;
    let at = FIGHTERS
        .iter()
        .filter(|n| !matches!(behaviour(run, n).as_str(), "asleep" | "removed" | "-"))
        .filter_map(|n| run.world.actor(run.placed(n).0).map(|a| a.position))
        .filter(|p| p.distance(from) < 200.0)
        .min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)))?;
    let want = (at.x - from.x).atan2(at.z - from.z).to_degrees();
    let off = (want - facing + 540.0).rem_euclid(360.0) - 180.0;
    Some(Stick::new((-off / 5.0).clamp(-1.0, 1.0), 0.0))
}

/// What the player's pad does through a ride.
#[derive(Clone, Copy, PartialEq)]
enum Play {
    /// The right stick on the nearest fighter, the bottom face held down
    /// (the machine fires while it's held), the left face pressed every
    /// 1.5 s (its punch) and the right face every 5 s (its shockwave, once
    /// its power is up).
    Fight,
    /// Nothing at all.
    Idle,
}

/// What a ride came to.
struct Ride {
    /// Steps with the machine walking, start to set-down.
    steps: u32,
    /// The copters killed (`Copters_Killed`).
    killed: i32,
    /// The furthest the torso turned off the machine's own facing, degrees.
    turned: f32,
    /// The furthest the machine's own turn buffer went, the script's sum of
    /// the right stick's pushes.
    buffer: f32,
    /// The furthest a shot flew from the torso, metres.
    flew: f32,
    /// Steps a shockwave (`SmartBombActor` clone) stood.
    bombs: usize,
}

/// The ride from an active turret to the set-down at the first area, the
/// pad by `play`. Fails on a stall.
fn ride(run: &mut Run, stops: &mut Vec<String>, play: Play) -> Ride {
    let c = Stick::new(0.0, 0.0);
    let id = run.placement(MACHINE);
    let (mut last, mut unmoved, mut turned) = (Vec3::ZERO, 0u32, 0.0f32);
    let (mut buffer, mut flew) = (0.0f32, 0.0f32);
    let template = |name: &str| {
        run.files
            .placed
            .iter()
            .find(|p| p.name == name)
            .map(|p| p.obj)
    };
    let (bullet, bomb) = (template(SHOT), template("SmartBombActor"));
    let mut bombs = 0usize;
    let mut power = 0i32;
    let started = run.steps;
    for k in 0..12_000u32 {
        if run.vm.removed(id) && !run.hero().hung {
            break;
        }
        let (stick, actions) = match play {
            Play::Fight => (
                aim(run).unwrap_or(c),
                [true, k % 90 == 45, k % 300 == 150, false],
            ),
            Play::Idle => (c, [false; 4]),
        };
        step(run, stops, c, stick, actions);
        if let Some((at, facing)) = torso(run) {
            let base = run
                .world
                .actor(run.placed(MACHINE).0)
                .map_or(facing, |a| a.angles.facing);
            turned = turned.max(((facing - base + 540.0).rem_euclid(360.0) - 180.0).abs());
            for (_, a) in run.world.actors() {
                if a.template.is_some() && a.template == bullet && !a.removed {
                    flew = flew.max(a.position.distance(at));
                }
                if a.template.is_some() && a.template == bomb && !a.removed {
                    bombs += 1;
                }
            }
            if let Some(Value::Int(p)) = run.vm.local(id, "powervalue").map(|v| run.vm.value(v)) {
                power = power.max(p);
            }
            match run.vm.local(id, "turnbuffer").map(|v| run.vm.value(v)) {
                Some(Value::Float(b)) => buffer = buffer.max(b.abs()),
                Some(Value::Int(b)) => buffer = buffer.max(b.unsigned_abs() as f32),
                _ => {}
            }
            unmoved = if at.distance(last) < 0.01 {
                unmoved + 1
            } else {
                0
            };
            last = at;
            assert!(
                unmoved < STALL,
                "the machine stalled at {at}, step {}",
                run.steps
            );
        }
    }
    println!("power {power} at most");
    for f in FIGHTERS {
        println!(
            "{f}: {} at {}",
            behaviour(run, f),
            run.world
                .actor(run.placed(f).0)
                .map_or(Vec3::ZERO, |a| a.position)
        );
    }
    let killed = match global(run, "Copters_Killed") {
        Some(Value::Int(n)) => n,
        _ => 0,
    };
    Ride {
        steps: run.steps - started,
        killed,
        turned,
        buffer,
        flew,
        bombs,
    }
}

/// Set down on foot at the first area, and walking on from there.
fn set_down(run: &mut Run, stops: &mut Vec<String>) {
    assert!(run.vm.removed(run.placement(MACHINE)), "the machine off");
    for _ in 0..60 {
        still(run, stops, [false; 4]);
    }
    let me = run.hero().pivot;
    assert!(!run.hero().hung, "off the machine");
    assert!(run.hero().footing.supported, "on the ground at {me}");
    assert!(me.distance(AREA_1) < 1.0, "at the first area: {me}");
    let c = Stick::new(0.0, 0.0);
    for _ in 0..120 {
        step(run, stops, Stick::new(0.0, 1.0), c, [false; 4]);
    }
    let moved = run.hero().pivot.distance(me);
    println!("walked {moved:.2} m from {me}");
    assert!(moved > 3.0, "{moved}");
}

/// openspec AS.1801, AS.1802: the opening played to its end hands him to
/// the first war machine; calibrated by the left stick, it walks its path
/// by itself while his right stick turns its torso onto the copters and
/// the bottom face shoots them down, and at its path's end it sets him
/// down on foot in the first area. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_opening_and_first_ride_by_his_pad() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_209(&mut stops);
    let ended = opening(&mut run, &mut stops, false);
    calibrate(&mut run, &mut stops);
    let r = ride(&mut run, &mut stops, Play::Fight);
    println!(
        "opening over at {ended}; ride {} steps, {} copters shot down, torso turned {:.1} deg, turn buffer {:.1}, a shot {:.1} m out at most, a shockwave {} steps",
        r.steps, r.killed, r.turned, r.buffer, r.flew, r.bombs
    );
    // The first fighter hovers over the canyon as the machine comes and is
    // shot down; the second wakes late, by the first area, and this
    // driver's aim (the torso's heading alone, no tilt) needn't reach it
    // before the ride ends.
    assert!(r.killed >= 1, "a fighter shot down: {}", r.killed);
    assert_eq!(
        behaviour(&run, FIGHTERS[0]),
        "removed",
        "the first shot down"
    );
    assert!(
        r.buffer >= 20.0,
        "his right stick in the machine's turn: {}",
        r.buffer
    );
    assert!(r.flew > 30.0, "its shots flew: {} m", r.flew);
    // Its power charges off the ledges' generators, which AS.1842 lists:
    // no shockwave yet.
    assert_eq!(r.bombs, 0, "no shockwave without its power");
    set_down(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:?}");
    println!("load at end: {}", load());
}

/// openspec AS.1801: the opening skipped by △ hands him to the machine
/// all the same.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_opening_skipped_hands_him_to_the_machine() {
    let mut stops = Vec::new();
    let mut run = joined_209(&mut stops);
    let ended = opening(&mut run, &mut stops, true);
    println!("skipped, over at {ended}");
    assert!(ended < 1500, "skipped: {ended}");
    calibrate(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:?}");
}

/// openspec AS.1802: a player who does nothing once his turret is on is
/// carried the whole way and set down in the first area; his right stick
/// left alone turns nothing.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_first_ride_carries_an_idle_player_to_the_first_area() {
    let mut stops = Vec::new();
    let mut run = joined_209(&mut stops);
    opening(&mut run, &mut stops, true);
    calibrate(&mut run, &mut stops);
    let r = ride(&mut run, &mut stops, Play::Idle);
    println!(
        "idle ride {} steps, {} copters killed, turn buffer {:.1}",
        r.steps, r.killed, r.buffer
    );
    assert_eq!(r.killed, 0, "nothing shot");
    assert_eq!(r.flew, 0.0, "no shot");
    assert_eq!(r.bombs, 0, "no shockwave");
    assert!(
        r.buffer < 1.0,
        "the torso turned by nobody's stick: {}",
        r.buffer
    );
    set_down(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:?}");
}

/// openspec AS.1802: the machine losing its health starts its ride again
/// from its own start with him in it, and the ride still ends in the first
/// area.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_first_machine_lost_starts_its_ride_again() {
    let mut stops = Vec::new();
    let mut run = joined_209(&mut stops);
    opening(&mut run, &mut stops, true);
    calibrate(&mut run, &mut stops);
    let start = run.at(MACHINE);
    // Its death 600 steps in, its torso by then well down the canyon.
    let mut reset_to = None;
    let id = run.placement(MACHINE);
    for _ in 0..600 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let before = run.world.actor(run.placed(MACHINE).0).unwrap().position;
    assert!(before.distance(start) > 20.0, "under way: {before}");
    assert!(run.vm.set_local(id, "dead", Value::Int(1)), "its death");
    for _ in 0..900 {
        still(&mut run, &mut stops, [false; 4]);
        let now = run.world.actor(run.placed(MACHINE).0).unwrap().position;
        if now.distance(start) < 5.0 {
            reset_to = Some(now);
            break;
        }
    }
    let reset_to = reset_to.expect("back at its start");
    assert!(run.hero().hung, "still in it");
    println!("lost at {before}, again from {reset_to}");
    let r = ride(&mut run, &mut stops, Play::Idle);
    println!("the ride again {} steps", r.steps);
    set_down(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:?}");
}

/// openspec AS.1862: his figure taken off the portal mid-ride (the TV's
/// deactivate) and put back 2 s later: the new actor is hung in the machine
/// again, the ride goes on and sets him down in the first area. Nothing
/// stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_figure_lifted_mid_ride_rides_on_to_the_first_area() {
    let mut stops = Vec::new();
    let mut run = joined_209(&mut stops);
    opening(&mut run, &mut stops, true);
    calibrate(&mut run, &mut stops);
    for _ in 0..1500 {
        still(&mut run, &mut stops, [false; 4]);
    }
    // Where he rides on the torso, its own offset from it as it walks.
    let offset = |run: &Run| {
        let (at, _) = torso(run).expect("the machine's torso");
        let me = run.hero().pivot;
        Vec3::new(me.x - at.x, me.y - at.y, me.z - at.z)
    };
    let before = offset(&run);
    assert!(run.hero().hung, "in the machine before");
    run.deactivate().unwrap_or_else(|h| panic!("{h}"));
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    for _ in 0..60 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let after = offset(&run);
    println!("off the torso {before} before the lift, {after} back");
    assert!(run.hero().hung, "hung again: {}", run.hero().pivot);
    assert!(
        after.length() < before.length() + 2.0,
        "on the torso where he rode: {after} against {before}"
    );
    let r = ride(&mut run, &mut stops, Play::Idle);
    println!("the ride on {} steps", r.steps);
    set_down(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:?}");
}

/// The run as [`joined_209`], with `character` on the portal in Eruptor's
/// place.
fn joined_209_as(stops: &mut Vec<String>, character: Character) -> Run {
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL_209,
        Setup {
            character: Some(character),
            ..setup()
        },
    );
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    run
}

/// openspec AS.1872's lane: a Giant in the first war machine. Tree Rex,
/// hung in the machine by the opening, rides on his capsule at the scale
/// the seat's script sets (65 % of his own here, against his 100 % on
/// foot), is carried the whole first ride idle without the ride stalling on
/// his body, and is set down on foot in the first area on his full capsule
/// (the original's walk body, AS.1872), walking on. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_209s_first_ride_carries_a_giant_to_the_first_area() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_209_as(&mut stops, TREE_REX);
    opening(&mut run, &mut stops, true);
    let seated = *run.hero().solid();
    let scale = run
        .world
        .actor(run.hero)
        .map(|a| a.scale)
        .unwrap_or_default();
    println!("in the seat {seated:?}, scale {scale:?}");
    calibrate(&mut run, &mut stops);
    let r = ride(&mut run, &mut stops, Play::Idle);
    println!("a Giant's idle ride {} steps", r.steps);
    set_down(&mut run, &mut stops);
    let walking = *run.hero().solid();
    println!("set down on {walking:?}");
    assert!(
        (reach_of(&walking) - 2.0836).abs() < 1e-3,
        "on foot on his own capsule: {walking:?}"
    );
    assert!(
        reach_of(&seated) < reach_of(&walking),
        "smaller in the seat: {seated:?} against {walking:?}"
    );
    assert!(stops.is_empty(), "{stops:?}");
    println!("load at end: {}", load());
}
