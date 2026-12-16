//! Level 206 on the dump (openspec AS.3191-3193, AS.3200, AS.3202): its
//! start where the opening sets him down, the opening played and skipped, a
//! figure lifted and swapped during it, the balloonist's walk and the
//! first-wall scene, the driven way into the troll house and through its
//! fight, and the quit's save from a run at seven done.

use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;
use guac_script::{Mode, Value};
use guac_server::saves::SaveValues;
use guacamole::script_engine::Pad;
use guacamole::story_save::{self, Session};

mod common;
#[path = "drive_lists/level_206.rs"]
mod drive_lists;

use common::*;

const LEVEL: &str = guacamole::level_206::LEVEL;
const INTRO: &str = "206_IGC_Intro";
const BALLOONIST: &str = "1_Flynn_at_Start_of_Level";
const FIRST_WALL: &str = "206_IGC_First_Wall";
const FIRST_WALL_SCENE: &str = "206_IGC_FW";
const SETUP_001: &str = "Setup_001_Controller";
const TROLLS: [&str; 2] = ["Enemy_Troll_Near(1)", "Enemy_Troll_Near(3)"];
/// The troll house's gate to its bombs, which Setup_001's end lowers.
const SPIKE_GATE: &str = "Spike_Gate_Metal_Template(2)";
const BOMBS: &str = "Tool_Spawner_Set_ID(1)";
/// Where the opening adds him and leaves him: `p1_Giant WP`'s first
/// waypoint on the landing platform.
const START: Vec3 = Vec3::new(-386.511, 22.258, -303.263);
const HOST: &str = "01HOSTPROFILE";

fn setup() -> Setup {
    Setup {
        interface: true,
        props: true,
        sounds: true,
        posed_rigs: true,
        static_nodes: true,
        lightning: true,
        ..Setup::default()
    }
}

fn step(run: &mut Run, stops: &mut Vec<String>, stick: Stick, actions: [bool; 4]) {
    run.bench.pads[0] = Pad {
        stick,
        actions,
        connected: true,
    };
    stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
}

fn still(run: &mut Run, stops: &mut Vec<String>, actions: [bool; 4]) {
    step(run, stops, Stick::new(0.0, 0.0), actions);
}

fn joined_206(stops: &mut Vec<String>) -> Run {
    let (mut run, _) = run_on_level(Mode::Play, LEVEL, setup());
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    run
}

fn global(run: &Run, name: &str) -> Option<Value> {
    let g = run.vm.program().global_named(name)?;
    run.vm.global_peek(g).map(|v| run.vm.value(v))
}

fn intro_over(run: &Run) -> bool {
    run.vm.removed(run.placement(INTRO))
        && cutscene_name(run).is_none()
        && !guacamole::anchors::scene_holds(&run.vm)
}

/// In the troll house's rooms, which stand far under the level.
fn in_the_house(run: &Run) -> bool {
    run.hero().pivot.y < -250.0
}

/// No reach off the list that 206's allowance doesn't excuse.
fn off_list_clean(run: &Run) -> bool {
    guacamole::off_list::unexcused(&run.vm, LEVEL).is_empty()
}

/// The HUD back, him on the ground, and a full stick walks him 3 m or more.
fn walks_on(run: &mut Run, stops: &mut Vec<String>) {
    for _ in 0..120 {
        still(run, stops, [false; 4]);
    }
    assert!(
        !guacamole::scripts::player_hud_hidden(&run.vm),
        "the HUD back"
    );
    assert!(run.hero().footing.supported, "on the ground");
    let at = run.hero().pivot;
    for _ in 0..300 {
        step(run, stops, Stick::new(0.0, 1.0), [false; 4]);
    }
    let moved = run.hero().pivot.distance(at);
    println!("walked {moved:.2} m from {at}");
    assert!(moved > 3.0, "{moved}");
}

/// What the opening came to: its scenes' cast, how long he hung in them,
/// the step it ended.
struct Opening {
    cast: Vec<String>,
    hung: u32,
    ended: Option<u32>,
}

/// The opening stepped to its end, △ tapped every 20 steps from step 130
/// when `skip`; `during` run on each step first.
fn opening(
    run: &mut Run,
    stops: &mut Vec<String>,
    skip: bool,
    during: &mut dyn FnMut(&mut Run, &mut Vec<String>),
) -> Opening {
    let mut o = Opening {
        cast: Vec::new(),
        hung: 0,
        ended: None,
    };
    for k in 0..6000u32 {
        during(run, stops);
        still(
            run,
            stops,
            [false, false, false, skip && k > 130 && k % 20 == 10],
        );
        o.hung += u32::from(run.hero().hung);
        for a in scene_actors(run).into_iter().flatten() {
            if !o.cast.contains(&a) {
                o.cast.push(a);
            }
        }
        if k > 100 && intro_over(run) {
            o.ended = Some(run.steps);
            break;
        }
    }
    println!(
        "cast {:?}, hung {} steps, over at {:?}: {}",
        o.cast,
        o.hung,
        o.ended,
        run.hero().pivot
    );
    o
}

/// openspec AS.3191: before any hero is in, the level's start is where the
/// opening adds him, on the landing platform's ground, not the lock
/// template's corner 500 m off with nothing under it.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_start_is_on_the_landing_platform() {
    let (run, _) = run_on_level(Mode::Play, LEVEL, setup());
    let at = run.hero().pivot;
    println!("start {at}");
    assert!(at.distance(START) < 1.0, "{at}");
}

/// openspec AS.3192: the opening (`206_IGC_Intro`, on `scripts::INTROS`)
/// played to its end lands the pod and hands him over on the platform on
/// his feet with the HUD back, nothing stopped. `IGC_State` reads 2: Cali's
/// `wait for approach` (range 300 ft, the platform 257 ft off) writes 2 on
/// every step no scene holds, ahead of its 50 ft check, so she overwrites
/// the opening's 1 as he's set down (a skip hands over before her turn).
/// No script tells 1 from 2. Before the opening holds she writes nothing:
/// she wakes only once he's in (AS.3420).
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_opening_plays_to_its_end_and_hands_him_over() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined_206(&mut stops);
    let o = opening(&mut run, &mut stops, false, &mut |_, _| {});
    let ended = o.ended.expect("it ends");
    assert!(ended > 600, "played, not skipped: {ended}");
    assert!(o.hung > 300, "held in its scenes: {}", o.hung);
    assert_eq!(global(&run, "IGC_State"), Some(Value::Int(2)));
    let at = run.hero().pivot;
    assert!(at.distance(START) < 3.0, "on the platform: {at}");
    walks_on(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The balloonist's greeting as he reaches his path's end.
const GREETING: &str = "vo_flynn_lvl206_001";

/// openspec AS.3420, AS.3302: from the load, Cali listed (AS.3196) and her
/// range of 300 ft taking in the platform 257 ft off, the balloonist stands
/// on his spot through the whole played opening and greets once, after it:
/// nothing wakes by its range before a hero is in (the bench joins him at
/// step 2, a step after the opening holds), so she can't write `IGC_State`
/// in the steps before the opening puts him to sleep. Measured from the
/// level's start before he was in, she wrote 2 on step 1, he walked 8.7 m
/// off his spot and greeted under the opening's first shots and again at
/// its end.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_balloonist_greets_once_after_the_opening() {
    let mut stops = Vec::new();
    let (mut run, _) = run_on_level(Mode::Play, LEVEL, setup());
    let spot = run.at(BALLOONIST);
    let mut lines = Lines::default();
    let mut off_spot = 0.0f32;
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
        lines.record(&run);
        off_spot = off_spot.max(run.at(BALLOONIST).distance(spot));
    }
    assert_eq!(
        global(&run, "IGC_State"),
        Some(Value::Int(0)),
        "nothing written before he's in"
    );
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let o = opening(&mut run, &mut stops, false, &mut |run, _| {
        lines.record(run);
        off_spot = off_spot.max(run.at(BALLOONIST).distance(spot));
    });
    let ended = o.ended.expect("it ends");
    println!("off his spot through the opening at most {off_spot:.2} m; over at {ended}");
    assert!(
        off_spot < 0.5,
        "on his spot through the opening: {off_spot}"
    );
    for _ in 0..900 {
        still(&mut run, &mut stops, [false; 4]);
        lines.record(&run);
    }
    let greetings: Vec<u64> = lines
        .voices
        .iter()
        .filter(|v| v.sound == GREETING)
        .map(|v| v.started)
        .collect();
    println!("greetings started at {greetings:?}");
    assert_eq!(greetings.len(), 1, "once: {greetings:?}");
    // As the opening ends (its last step sets `IGC_State` 1, a step before
    // the scene lets go), not under its first shots.
    assert!(
        greetings[0] + 5 >= u64::from(ended),
        "at the opening's end: {greetings:?} against {ended}"
    );
    assert!(stops.is_empty(), "{stops:#?}");
}

/// openspec AS.3192: the opening skipped by △ hands him over as its end
/// does. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_opening_skipped_by_triangle_hands_him_over() {
    let mut stops = Vec::new();
    let mut run = joined_206(&mut stops);
    let o = opening(&mut run, &mut stops, true, &mut |_, _| {});
    let ended = o.ended.expect("it ends");
    assert!(ended < 400, "skipped: {ended}");
    assert_eq!(global(&run, "IGC_State"), Some(Value::Int(1)));
    let at = run.hero().pivot;
    assert!(at.distance(START) < 3.0, "on the platform: {at}");
    walks_on(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
}

/// openspec AS.3192: his figure lifted off the portal 200 steps into the
/// opening and put back 2 s later, then swapped 200 steps on: the opening
/// plays on to its end and hands the swapped hero over on his feet.
/// Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_figure_lifted_and_swapped_during_the_opening_is_handed_over() {
    let mut stops = Vec::new();
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL,
        Setup {
            spare: Some(HEX),
            ..setup()
        },
    );
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let first = run.hero;
    let mut k = 0u32;
    let o = opening(&mut run, &mut stops, false, &mut |run, _| {
        k += 1;
        match k {
            200 => run.deactivate().map(drop).unwrap_or_else(|h| panic!("{h}")),
            320 => run.join().unwrap_or_else(|h| panic!("{h}")),
            520 => run.swap_to().unwrap_or_else(|h| panic!("{h}")),
            _ => {}
        }
    });
    assert!(k > 520, "the swap made before its end: {k}");
    assert!(o.ended.is_some(), "it ends");
    assert_ne!(run.hero, first, "the swapped hero");
    let at = run.hero().pivot;
    assert!(at.distance(START) < 4.0, "on the platform: {at}");
    walks_on(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
}

/// openspec AS.3193: past the opening (skipped) the balloonist walks to
/// the end of his path and stays; the hero walked to the first wall sets
/// its scene off, which plays, is skipped by △ and takes itself off.
/// Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_balloonist_walks_and_the_first_wall_scene_plays() {
    let mut stops = Vec::new();
    let mut run = joined_206(&mut stops);
    let o = opening(&mut run, &mut stops, true, &mut |_, _| {});
    assert!(o.ended.is_some(), "the opening ends");
    for _ in 0..600 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let stands = run.at(BALLOONIST);
    let path_end = run
        .files
        .placed
        .iter()
        .find(|p| p.name == BALLOONIST)
        .and_then(|p| p.waypoints.last())
        .map(|w| run.files.points[w])
        .expect("his path");
    println!("balloonist at {stands}, his path's end {path_end}");
    assert!(
        Vec3::new(stands.x - path_end.x, 0.0, stands.z - path_end.z).length() < 2.0,
        "at his path's end: {stands}"
    );
    // West of the scene's trigger, a thin box across the way at x -350.4,
    // walked east through it.
    run.put(Vec3::new(-356.0, 22.5, -299.0), 0.0);
    let mut seen = false;
    let mut over = None;
    for k in 0..3000u32 {
        run.bench.view = 90.0;
        run.bench.hold_view = true;
        let east = if k < 90 && cutscene_name(&run).is_none() {
            Stick::new(0.0, 1.0)
        } else {
            Stick::new(0.0, 0.0)
        };
        step(
            &mut run,
            &mut stops,
            east,
            [false, false, false, k % 40 == 20],
        );
        seen |= cutscene_name(&run).as_deref() == Some(FIRST_WALL_SCENE);
        if k % 100 == 0 {
            let (h, _) = run.placed(FIRST_WALL);
            let b = run
                .vm
                .placement_of(h)
                .and_then(|id| run.vm.behaviour(id))
                .map(str::to_owned);
            println!(
                "  k {k}: first wall {b:?}, scene {:?}, cutscene state {:?}, hero {}, balloonist {}",
                cutscene_name(&run),
                global(&run, "Cutscene State"),
                run.hero().pivot,
                run.at(BALLOONIST)
            );
        }
        if run.vm.removed(run.placement(FIRST_WALL)) && cutscene_name(&run).is_none() {
            over = Some(k);
            break;
        }
    }
    println!("first wall: seen {seen}, over {over:?}");
    assert!(seen, "its scene");
    assert!(over.is_some(), "over");
    walks_on(&mut run, &mut stops);
    assert!(stops.is_empty(), "{stops:#?}");
}

fn saved_run(stops: &mut Vec<String>) -> (Run, Session) {
    let (layout, mut values) = {
        let (mut run, mut session) =
            served_run_with(setup(), Session::new(Some(HOST.into())), stops);
        quit_save(&mut run, &mut session)
    };
    let flags = values.params.get_mut("level flags").expect("level flags");
    for (i, a) in values.adventures.iter().enumerate() {
        if BEFORE_206.iter().any(|p| a.starts_with(p)) {
            flags[i] |= 1;
        }
    }
    let mut session = Session::new(Some(HOST.into()));
    session.stored = Some((layout, values));
    let (run, session) = served_run_with(setup(), session, stops);
    assert_eq!(session.report.start.as_deref(), Some("stored"));
    (run, session)
}

/// The seven story adventures before 206, by their titles' prefixes.
const BEFORE_206: [&str; 7] = [
    "Level_213_",
    "Level_214_",
    "Level_201_",
    "Level_205_",
    "Level_208_",
    "Level_209_",
    "Level_210_",
];

/// 206 started with `session` served from its first step, joined.
fn served_run_with(with: Setup, mut session: Session, stops: &mut Vec<String>) -> (Run, Session) {
    let (mut run, _) = run_on_level(Mode::Play, LEVEL, with);
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
        serve(&mut run, &mut session);
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    for _ in 0..30 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
        serve(&mut run, &mut session);
    }
    (run, session)
}

/// The story session served one step, its writes kept at once.
fn serve(run: &mut Run, session: &mut Session) {
    let mut spawn = guacamole::scripts::headless_spawner(1 << 50);
    let mut engine = guacamole::script_engine::NoEngine;
    let mut host = guacamole::scripts::WorldHost {
        world: &mut run.world,
        engine: &mut engine,
        generator: &mut run.generator,
        spawn: &mut spawn,
    };
    story_save::serve(&mut run.vm, &mut host, session, LEVEL).unwrap_or_else(|h| panic!("{h}"));
    if session.take_write().is_some() {
        session.written(&mut run.world.save, Ok(()));
    }
}

/// The phone's quit where he stands: the pause menu's save off the run, and
/// its layout.
fn quit_save(run: &mut Run, session: &mut Session) -> (String, SaveValues) {
    let mut spawn = guacamole::scripts::headless_spawner(1 << 50);
    let mut engine = guacamole::script_engine::NoEngine;
    let mut host = guacamole::scripts::WorldHost {
        world: &mut run.world,
        engine: &mut engine,
        generator: &mut run.generator,
        spawn: &mut spawn,
    };
    assert!(
        story_save::quit_save_run(&mut run.vm, &mut host, session),
        "the quit's save"
    );
    let (who, layout, values) = session.take_write().expect("the quit's save");
    assert_eq!(who, HOST);
    (layout, values)
}

/// The titles of the adventures `values` hold done, in the save's order.
fn done_titles(values: &SaveValues) -> Vec<&str> {
    values
        .adventures
        .iter()
        .filter(|a| story_save::done(values, a))
        .map(String::as_str)
        .collect()
}

/// openspec AS.3200: a save at seven done (210 among them) served into 206
/// from its first step, and the quit's save made during the opening
/// resumes at hub stage 2 with 206 not done, where the balloonist offers it
/// again (`giants_hub`'s refusal). Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_quit_during_the_opening_resumes_at_the_hub() {
    let mut stops = Vec::new();
    let (mut run, mut session) = saved_run(&mut stops);
    for _ in 0..200 {
        still(&mut run, &mut stops, [false; 4]);
        serve(&mut run, &mut session);
    }
    assert!(cutscene_name(&run).is_some(), "in the opening");
    let (_, quit) = quit_save(&mut run, &mut session);
    println!("the quit's save: done {:?}", done_titles(&quit));
    assert_eq!(done_titles(&quit).len(), 7, "seven done");
    assert!(
        !done_titles(&quit)
            .iter()
            .any(|t| t.starts_with("Level_206_")),
        "206 not done"
    );
    assert_eq!(
        story_save::resume(Some(&quit)),
        story_save::Resume::Hub("level_hub_2_stage_2".into())
    );
    assert!(stops.is_empty(), "{stops:#?}");
}

/// Whether the placement `name` stands taken off, by the VM's record when it
/// runs a script, else by the world's.
fn taken_off(run: &Run, name: &str) -> bool {
    let (h, _) = run.placed(name);
    match run.vm.placement_of(h) {
        Some(id) => run.vm.removed(id),
        None => run.world.actor(h).is_some_and(|a| a.removed),
    }
}

/// openspec AS.3205: what 206's start takes off is its own scripts'. The
/// opening, as it starts, removes the groups `Titan_Chain` and
/// `Pushblock_Setups` (the Giant's chain pull and the push-block set-ups
/// past the dynamite wall), which `Kali_At_Wall_to_Blow_open.ai` resets
/// there; the balloonist's first-time set-up removes `Final Area_Flags`,
/// which `Activate_Final_Area_Flags.ai` resets. By step 30 the chain's peg
/// and wall, a push block, the opener under the block and a flag are off,
/// and the castle wall the way meets first stands.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_far_puzzles_are_parked_by_its_own_scripts() {
    let mut stops = Vec::new();
    let mut run = joined_206(&mut stops);
    for _ in 0..30 {
        still(&mut run, &mut stops, [false; 4]);
    }
    for name in [
        "Chain_Peg",
        "Chain_Complete_wall",
        "Push_Block_Template(12)",
        "Open_Interior_When_Block_here",
        "Flag(2)",
    ] {
        assert!(taken_off(&run, name), "{name} parked");
    }
    assert!(!taken_off(&run, "Breakable_Stone_Wall_Castle_206(1)"));
    assert!(stops.is_empty(), "{stops:#?}");
}

/// openspec AS.3301: the dynamite wall's plunger stands solid against the
/// hero: its solid is its scripts' collision, 3 ft across (the bench and
/// the TV build it a kinematic capsule), so Eruptor put 5 m south of it and
/// walked straight at it for 150 steps stops at its side, never nearer its
/// centre than his radius and its own, less a hair.
#[test]
#[ignore = "reads the Giants dump"]
fn level_206s_plunger_stops_him_at_its_side() {
    let mut stops = Vec::new();
    let mut run = joined_206(&mut stops);
    opening(&mut run, &mut stops, true, &mut |_, _| {});
    let at = run.at("Dyna_Plunger");
    // Put by her, Cali's approach plays her scene: skipped by △, then put
    // again once nothing holds him.
    run.put(at + Vec3::new(0.0, 0.3, -5.0), 0.0);
    let mut free = 0;
    for k in 0..3000u32 {
        let held = cutscene_name(&run).is_some() || guacamole::anchors::scene_holds(&run.vm);
        free = if held { 0 } else { free + 1 };
        if free > 60 {
            break;
        }
        still(
            &mut run,
            &mut stops,
            [false, false, false, held && k % 20 == 10],
        );
    }
    run.put(at + Vec3::new(0.0, 0.3, -5.0), 0.0);
    for _ in 0..20 {
        still(&mut run, &mut stops, [false; 4]);
    }
    println!("put at {}", run.hero().pivot);
    let mut nearest = f32::MAX;
    for _ in 0..150 {
        let me = run.hero().pivot;
        run.bench.view = (at.x - me.x).atan2(at.z - me.z).to_degrees();
        run.bench.hold_view = true;
        step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
        let p = run.hero().pivot;
        nearest = nearest.min(Vec3::new(p.x - at.x, 0.0, p.z - at.z).length());
    }
    run.bench.hold_view = false;
    let hero_radius = match run.hero().solid().shape {
        guac_motion::seam::Shape::Sphere { radius } => radius,
        other => panic!("Eruptor's solid {other:?}"),
    };
    // Its collision is 3 ft across: 0.457 m, less the convex hair.
    let side = hero_radius + 0.457 - 0.1;
    println!(
        "nearest {nearest:.2} m (his side {side:.2}), ends at {}",
        run.hero().pivot
    );
    assert!(nearest >= side, "into the plunger: {nearest:.2} m");
    assert!(nearest < side + 0.5, "walked up to it: {nearest:.2} m");
    assert!(stops.is_empty(), "{stops:#?}");
}
