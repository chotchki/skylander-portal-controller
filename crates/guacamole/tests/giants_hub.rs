//! The hub between chapters (openspec AS.46, AS.47, AU.6), headless with
//! guacamole's host on the TV's listing for each hub stage. Ignored by
//! default; they read `GUAC_GIANTS_DUMP` (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_hub -- --ignored --nocapture`

use guac_script::{Mode, Value};
use guac_server::saves::SaveValues;
use guacamole::story_save::{self, File, Layout, Live, Session};

mod common;

use common::*;

const HUB_1: &str = "level_hub_2_stage_1";

fn setup(scripts: &'static [&'static str]) -> Setup {
    Setup {
        interface: true,
        props: true,
        sounds: true,
        scripts,
        ..Setup::default()
    }
}

fn global(run: &Run, name: &str) -> Option<Value> {
    let g = run.vm.program().global_named(name)?;
    run.vm.global_peek(g).map(|v| run.vm.value(v))
}

fn zone(run: &Run) -> Option<Value> {
    let data = global(run, "level control data")?;
    run.vm
        .field(data, "atmospheric zone current")
        .map(|v| run.vm.value(v))
}

const STAGES: [(&str, &str); 4] = [
    ("level_hub_2_stage_1", "CS_Intro_Controller"),
    ("level_hub_2_stage_2", "CS_Hub_Intro_Stage2"),
    ("level_hub_2_stage_3", "CS_Hub_Intro_Stage3"),
    ("level_hub_2_stage_4", "CS_Hub_Intro_Stage4"),
];

/// Where every stage's intro hands the first player over: the first
/// waypoint of `CS_Hub_Intro_Final_Positions`, as each stage's file holds it.
const HANDED_OVER: [f32; 3] = [11.42, -12.62, 23.18];

/// The sky clones standing: each one's template's name, place, scale and
/// facing.
fn skies(run: &Run) -> Vec<(String, guac_motion::seam::Vec3, [f32; 3], f32)> {
    run.world
        .clones()
        .into_iter()
        .filter(|h| !run.world.removed(*h))
        .filter_map(|h| {
            let a = run.world.actor(h)?;
            let name = run.world.name(h).to_owned();
            let sky = name.to_ascii_lowercase().starts_with("skydome");
            sky.then_some((name, a.position, a.scale, a.angles.facing))
        })
        .collect()
}

/// openspec AS.47: every hub stage the resume can go to loads (stage 2
/// held no placement running `InitializeLevel.ai`, AS.50's "no start") and
/// starts at `CS_Hub_Intro_Final_Positions`' first waypoint; its intro, on
/// the TV's listing (`scripts::INTROS`), waits for the hero, plays once he's
/// in and its last scene hands him over at that same place; the stage's
/// sky is its controller's clone; nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn every_hub_stage_starts_where_its_intro_hands_him_over() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    for (stage, intro) in STAGES {
        let (mut run, _found) = run_on_level(Mode::Play, stage, setup(&[]));
        let start = run.hero().pivot;
        let intro = run.placement(intro);
        let mut stops = Vec::new();
        for _ in 0..2 {
            stops.extend(run.step_play().unwrap());
        }
        assert!(run.vm.is_suspended(intro), "{stage}: held for a hero");
        assert_eq!(run.vm.behaviour(intro), None, "{stage}");
        run.join().unwrap_or_else(|h| panic!("{stage}: {h}"));
        let joined = run.steps;
        let (mut began, mut gone) = (None, None);
        while gone.is_none() {
            assert!(
                run.steps < joined + 3600,
                "{stage}: no hand-over by step {}",
                run.steps
            );
            stops.extend(run.step_play().unwrap());
            if began.is_none() && cutscene_name(&run).is_some() {
                began = Some((run.steps, cutscene_name(&run)));
            }
            if run.vm.removed(intro) {
                gone = Some(run.steps);
            }
        }
        for _ in 0..30 {
            stops.extend(run.step_play().unwrap());
        }
        let at = run.hero().pivot;
        println!(
            "{stage}: start {start:?}; joined at {joined}, the intro's cutscene {began:?}, the intro off at {gone:?}; handed over at {at:?}; Levels_Completed {:?}, zone {:?}; skies {:?}",
            global(&run, "Levels_Completed"),
            zone(&run),
            skies(&run)
        );
        let handed = guac_motion::seam::Vec3::from_array(HANDED_OVER);
        let flat = |v: guac_motion::seam::Vec3| guac_motion::seam::Vec3::new(v.x, 0.0, v.z);
        assert!(
            flat(start).distance(flat(handed)) < 0.01,
            "{stage}: the load's start {start:?}"
        );
        assert!(
            flat(at).distance(flat(handed)) < 0.05,
            "{stage}: handed over at {at:?}"
        );
        assert!(began.is_some(), "{stage}: its intro's cutscene plays");
        assert!(
            stops.is_empty(),
            "{stage}: {:#?}",
            stops.iter().map(ToString::to_string).collect::<Vec<_>>()
        );
    }
    println!(
        "{:.1} s; load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// openspec AS.46: hub stage 1 after level 214 (`Levels_Completed` 2): its
/// stage's controller has taken off what the story moved past, and its sky
/// is its controller's clone of `Skydome_201` at the controller's place, at
/// 400 % on every axis, still with no player near its height and turning
/// 0.015° a step once one stands there, its atmospheric zone 201 on the VM,
/// the sky's model off the props part drawn by AS.63's rule; none of the
/// other three skydomes cloned.
#[test]
#[ignore = "reads the Giants dump"]
fn hub_stage_1s_sky_is_its_controllers_skydome() {
    let (mut run, _found) = run_on_level(Mode::Play, HUB_1, setup(&[]));
    let mut stops = Vec::new();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap());
    }
    // The stage's controller at its STARTUP after 214 (`Levels_Completed`
    // 2): the snowmen and the pirates' lights always, then its loop's
    // passes 0 and 1 (its index counting from 0), pass 1 the ice and snow,
    // the turret and Dreadbeard; pass 2's Mabu repairers and the crane's
    // blocker stand, and the snow barrels are the intro's to take off.
    let off = |name: &str| run.world.removed(run.placed(name).0);
    for name in [
        "Snowman(1)",
        "Snowman(2)",
        "PirateLights",
        "PirateLights2",
        "Ice",
        "IcePatch_03(6)",
        "Turret",
        "Dreadbeard",
    ] {
        assert!(off(name), "{name} off");
    }
    for name in [
        "MabuRepairGuy1",
        "CraneDoorBlocker",
        "barrel_snow_intact(1)",
    ] {
        assert!(!off(name), "{name} stands");
    }
    let controller = run.at("Skydome_Controller_Stage1");
    let sky = skies(&run);
    println!(
        "Levels_Completed {:?}, zone {:?}, the controller at {controller:?}, skies {sky:?}",
        global(&run, "Levels_Completed"),
        zone(&run)
    );
    assert_eq!(global(&run, "Levels_Completed"), Some(Value::Int(2)));
    assert_eq!(zone(&run), Some(Value::Int(201)));
    assert_eq!(sky.len(), 1, "{sky:?}");
    let (name, at, scale, facing) = sky[0].clone();
    assert_eq!(name, "Skydome_201");
    assert!(at.distance(controller) < 0.01, "{at:?}");
    assert_eq!(scale, [400.0; 3]);
    // Still until a player's in reach of its height, then turning once the
    // intro's cutscene is over (its idle holds through a cutscene).
    for _ in 0..60 {
        stops.extend(run.step_play().unwrap());
    }
    assert_eq!(skies(&run)[0].3, facing, "turning with no player");
    run.join().unwrap_or_else(|h| panic!("{h}"));
    while cutscene_name(&run).is_some() || run.steps < 200 {
        assert!(run.steps < 3600, "the intro's end");
        stops.extend(run.step_play().unwrap());
    }
    let (_, _, _, from) = skies(&run)[0].clone();
    for _ in 0..60 {
        stops.extend(run.step_play().unwrap());
    }
    let (_, _, _, later) = skies(&run)[0].clone();
    assert!(
        ((from - later) - 60.0 * 0.015).abs() < 0.001,
        "turned {}° in 60 steps",
        from - later
    );
    // Its model draws by AS.63's rule, off the props part.
    let usr = dump().join("PS3_GAME/USRDIR");
    let bytes = guac_extract::scripts::entry(&usr, &format!("level/{HUB_1}.bld")).unwrap();
    let level = guac_formats::igz::Igz::parse(&bytes).unwrap();
    let props = level_props_of(&level, HUB_1);
    let drawn: Vec<&str> = props
        .spawn_models
        .iter()
        .map(|&i| props.models[i].path.as_str())
        .filter(|p| p.contains("HuB_SKY_Models"))
        .collect();
    println!("the skies' models its clones draw: {drawn:?}");
    assert!(
        drawn.iter().any(|p| p.ends_with("/sky_201.mdl")),
        "{drawn:?}"
    );
    assert!(stops.is_empty(), "{stops:#?}");
}

/// The pads with the talk button (△, the walking pad's fourth action) down
/// or up, the stick at rest.
fn talk_button(run: &mut Run, down: bool) {
    // A kid mashing his first attack through the talk (openspec AS.670's
    // review): two steps down of every eight, when this thread asks it.
    let mashed = MASH_ATTACK.get() && run.steps % 8 < 2;
    run.bench.pads[0] = guacamole::script_engine::Pad {
        stick: guac_motion::stick::Stick::new(0.0, 0.0),
        actions: [mashed, false, false, down],
        connected: true,
    };
}

thread_local! {
    /// This test thread's talks mash the first attack ([`talk_button`]).
    static MASH_ATTACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// openspec AS.670, narrowed at its review: a talk's question is the TV's
/// to answer even while a kid mashes his first attack (the pad's bottom
/// face, the scripts' `accept button`) through it. Served to every script,
/// the cutscene menu's own read of accept took a mashed press the step its
/// question came up, before the TV's yes-or-no held the pads: Auric's and
/// Hatterson's talks ended with their questions never asked of the TV.
/// Served to the theatrical reports alone, each asks its one question and
/// takes the TV's answer. A minute or so.
#[test]
#[ignore = "reads the Giants dump"]
fn a_mashed_attack_leaves_a_talks_question_to_the_tv() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let (stage, intro) = STAGES[0];
    let (mut run, _found) = run_on_level(Mode::Play, stage, setup(&[]));
    let mut stops = Vec::new();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap());
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let intro = run.placement(intro);
    while !run.vm.removed(intro) {
        assert!(run.steps < 3600, "the intro's end");
        stops.extend(run.step_play().unwrap());
    }
    for _ in 0..30 {
        stops.extend(run.step_play().unwrap());
    }
    MASH_ATTACK.set(true);
    for name in ["Auric", "Hatterson"] {
        let at = run.at(name);
        let t = talk(
            &mut run,
            &mut stops,
            at + guac_motion::seam::Vec3::new(1.5, 0.5, 1.5),
            |_| true,
        );
        println!("{name}, attack mashed: {t:?}");
        assert!(t.ended.is_some(), "{name}'s talk ends: {t:?}");
        assert_eq!(t.asked.len(), 1, "{name}'s question is the TV's: {t:?}");
    }
    MASH_ATTACK.set(false);
    assert!(stops.is_empty(), "{stops:?}");
    println!(
        "{:.1} s, {} steps, load at end: {}",
        started.elapsed().as_secs_f64(),
        run.steps,
        load()
    );
}

/// A question asked on a talk: its string's name (the dialogue's id; its
/// line is never in the tree), a hash of the line the interface read for it
/// at run time (none unread), Yes first, and the answer given.
#[derive(Debug, Clone, PartialEq)]
struct Asked {
    id: Option<String>,
    line: Option<u64>,
    yes_first: bool,
    yes: bool,
}

/// What a talk came to: the cutscene it started, when it ended, each
/// question asked on the way with the answer given, and the steps the
/// portal rested under the game's pause (AS.125's review).
#[derive(Debug, Default)]
struct Talk {
    cutscene: Option<(u32, Option<String>)>,
    ended: Option<u32>,
    asked: Vec<Asked>,
    rested: Vec<u32>,
}

fn hash(line: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    line.hash(&mut h);
    h.finish()
}

/// How long a question stays up before its answer, steps: a player reads
/// it, and the menu's own tick runs meanwhile (the au-chests review: its
/// focus stopped the UI on a colour's multiply 40 steps in, which an answer
/// on the first step never reached).
const READING: u32 = 90;

/// The hero set down at `at`, then the talk button pressed every 20 steps
/// until a cutscene starts, and the steps run until it ends (or the run
/// changes level), each question answered by `answer` (its string's name to
/// yes or no) as the TV's modal answers it ([`guacamole::prompt::answer`]),
/// [`READING`] steps on.
fn talk(
    run: &mut Run,
    stops: &mut Vec<guac_script::Halt>,
    at: guac_motion::seam::Vec3,
    answer: impl Fn(&str) -> bool,
) -> Talk {
    run.put(at, 0.0);
    for _ in 0..10 {
        stops.extend(run.step_play().unwrap());
    }
    let mut out = Talk::default();
    let mut read = 0;
    for k in 0..3600u32 {
        talk_button(run, out.cutscene.is_none() && k % 20 == 0);
        stops.extend(run.step_play().unwrap());
        if guacamole::scripts::portal_suspended(&run.vm) {
            out.rested.push(run.steps);
        }
        let cs = cutscene_name(run);
        if out.cutscene.is_none() && cs.is_some() {
            out.cutscene = Some((run.steps, cs.clone()));
        }
        if let Some(p) = guacamole::prompt::up(&run.vm, &run.world) {
            read += 1;
            if read < READING {
                continue;
            }
            read = 0;
            let id = match p.question {
                Value::Object(o) => run.vm.program().name_of(o).map(str::to_owned),
                _ => None,
            };
            let yes = answer(id.as_deref().unwrap_or_default());
            let answered = run
                .with_host(|vm, host| guacamole::prompt::answer(vm, host, &p, yes))
                .unwrap_or_else(|h| panic!("the answer: {h}"));
            assert!(answered, "{id:?}");
            // The line the modal draws is the one the interface reads for
            // that string, read again here at run time.
            assert_eq!(p.text, run.world.text_of(p.question), "{id:?}");
            out.asked.push(Asked {
                line: p.text.as_deref().filter(|t| !t.trim().is_empty()).map(hash),
                id,
                yes_first: p.yes_first,
                yes,
            });
        }
        if out.cutscene.is_some() && cs.is_none() {
            out.ended = Some(run.steps);
            break;
        }
        if run.world.level_change().is_some() {
            break;
        }
    }
    talk_button(run, false);
    out
}

/// Flynn at the helm and Cali on the main deck, where a player talks to
/// each (within their dialogues' active ranges, 25 ft and 15 ft).
const BY_FLYNN: [f32; 3] = [0.10, -4.64, 47.5];
const BY_CALI: [f32; 3] = [-10.30, -12.61, 16.91];

/// openspec AU.6: hub stage 1's way into the next chapter after level 214,
/// on the TV's listing (`scripts::HUB_SCRIPTS`): Flynn first sends the
/// player to Cali (a pan to her, no question, no level change); Cali's
/// intro asks her challenge question (`03_Cali_WantToTry?`, its line read),
/// answered no as the TV's modal answers, and ends, `Cali_Intro` 1; then
/// Flynn's outro asks his ready question (`201_Flynn_YES/NO_string`, its
/// line read and another), answered yes, and ends on `Change Level` set to
/// `Level_201`, which
/// the run asks for as the level switch would: level 201 by name, the
/// first chapter the hub offers after 214. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn hub_stage_1s_way_on_is_cali_then_flynn_into_level_201() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let (mut run, _found) = run_on_level(Mode::Play, HUB_1, setup(&[]));
    let mut stops = Vec::new();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap());
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let intro = run.placement("CS_Intro_Controller");
    while !run.vm.removed(intro) {
        assert!(run.steps < 3600, "the intro's end");
        stops.extend(run.step_play().unwrap());
    }
    assert_eq!(global(&run, "Cali_Intro"), Some(Value::Int(0)));
    // openspec AU.28, AU.34: the people the TV draws, Flynn and Cali among
    // them, their own scripts running, unwalked, each on a model of the
    // level's creatures. A template among them runs nothing and draws
    // nothing.
    let skinned: Vec<String> = skinned_models_of(HUB_1)
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    let mut people: Vec<(String, bool, Option<String>)> = run
        .world
        .people()
        .into_iter()
        .map(|h| {
            let name = run.world.name(h).to_owned();
            let model = run
                .files
                .placed
                .iter()
                .find(|p| p.obj.unit == LEVEL && p.name == name)
                .and_then(|p| p.model.clone());
            (name, run.vm.placement_of(h).is_some(), model)
        })
        .collect();
    people.sort();
    println!("the people: {people:?}; the creature models: {skinned:?}");
    let running: Vec<_> = people.iter().filter(|p| p.1).collect();
    for name in ["Cali", "Flynn"] {
        assert!(running.iter().any(|p| p.0 == name), "{name}'s script runs");
    }
    for (name, _, model) in running {
        let model = model.as_ref().expect("a model");
        assert!(skinned.contains(model), "{name}'s {model}");
    }
    let v = guac_motion::seam::Vec3::from_array;
    let first = talk(&mut run, &mut stops, v(BY_FLYNN), |_| true);
    println!(
        "Flynn first: {first:?}; Cali_Intro {:?}",
        global(&run, "Cali_Intro")
    );
    assert!(
        first.cutscene.is_some() && first.ended.is_some(),
        "{first:?}"
    );
    assert!(first.asked.is_empty(), "{first:?}");
    assert!(run.world.level_change().is_none());
    let cali = talk(&mut run, &mut stops, v(BY_CALI), |_| false);
    println!(
        "Cali: {cali:?}; Cali_Intro {:?}",
        global(&run, "Cali_Intro")
    );
    assert_eq!(
        cali.cutscene.as_ref().and_then(|c| c.1.as_deref()),
        Some("IGC_Cali_Intro")
    );
    assert!(cali.ended.is_some(), "{cali:?}");
    let [asked] = cali.asked.as_slice() else {
        panic!("one question: {cali:?}");
    };
    assert_eq!(asked.id.as_deref(), Some("03_Cali_WantToTry?"), "{cali:?}");
    assert!(asked.line.is_some(), "its line read: {cali:?}");
    assert!(asked.yes_first && !asked.yes, "{cali:?}");
    let cali_line = asked.line;
    assert_eq!(global(&run, "Cali_Intro"), Some(Value::Int(1)));
    assert!(run.world.level_change().is_none());
    let flynn = talk(&mut run, &mut stops, v(BY_FLYNN), |_| true);
    let change = run.world.level_change().cloned();
    println!(
        "Flynn: {flynn:?}; Change Level {:?}; the level change {change:?}",
        global(&run, "Change Level")
    );
    assert_eq!(
        flynn.cutscene.as_ref().and_then(|c| c.1.as_deref()),
        Some("HS2 - Outro")
    );
    let [asked] = flynn.asked.as_slice() else {
        panic!("one question: {flynn:?}");
    };
    assert_eq!(
        asked.id.as_deref(),
        Some("201_Flynn_YES/NO_string"),
        "{flynn:?}"
    );
    assert!(asked.line.is_some(), "its line read: {flynn:?}");
    assert_ne!(asked.line, cali_line, "a line of its own");
    assert!(asked.yes_first && asked.yes, "{flynn:?}");
    let change = change.expect("a level change");
    assert_eq!(change.name, "level_201");
    assert!(
        stops.is_empty(),
        "{:#?}",
        stops.iter().map(ToString::to_string).collect::<Vec<_>>()
    );
    println!(
        "{:.1} s; load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// openspec AS.1861: hub stage 1 with five story levels done (213, 214,
/// 201, 205, 208: `Levels_Completed` 5, written before the stage's first
/// step as a save's load leaves it, the count Flynn's start reads), past
/// Cali, Flynn's question answered yes asks for level 209 by its archive's
/// name. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn flynn_sends_a_kid_past_208_into_209() {
    let (mut run, _found) = run_on_level(Mode::Play, HUB_1, setup(&[]));
    let done = run
        .vm
        .program()
        .global_named("Levels_Completed")
        .expect("Levels_Completed");
    assert!(run.vm.set_global(done, Value::Int(5)));
    let mut stops = Vec::new();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap());
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let intro = run.placement("CS_Intro_Controller");
    while !run.vm.removed(intro) {
        assert!(run.steps < 3600, "the intro's end");
        stops.extend(run.step_play().unwrap());
    }
    assert_eq!(global(&run, "Levels_Completed"), Some(Value::Int(5)));
    let cali = run.vm.program().global_named("Cali_Intro").unwrap();
    assert!(run.vm.set_global(cali, Value::Int(1)));
    let v = guac_motion::seam::Vec3::from_array;
    let flynn = talk(&mut run, &mut stops, v(BY_FLYNN), |_| true);
    let change = run.world.level_change().cloned();
    println!("Flynn: {flynn:?}; the level change {change:?}");
    assert_eq!(flynn.asked.len(), 1, "his question: {flynn:?}");
    assert!(flynn.asked[0].yes, "{flynn:?}");
    assert_eq!(
        change.expect("a level change").name,
        guacamole::level_209::LEVEL
    );
    assert!(
        stops.is_empty(),
        "{:#?}",
        stops.iter().map(ToString::to_string).collect::<Vec<_>>()
    );
}

/// openspec AS.2854: hub stage 1 with six story levels done (213, 214, 201,
/// 205, 208, 209: `Levels_Completed` 6, as a save past 209 or one made
/// inside 210 loads it), past Cali, Flynn's question answered yes asks for
/// level 210 by its archive's name, which the TV plays: no refusal.
/// Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn flynn_sends_a_kid_past_209_into_210() {
    let (mut run, _found) = run_on_level(Mode::Play, HUB_1, setup(&[]));
    let done = run
        .vm
        .program()
        .global_named("Levels_Completed")
        .expect("Levels_Completed");
    assert!(run.vm.set_global(done, Value::Int(6)));
    let mut stops = Vec::new();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap());
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let intro = run.placement("CS_Intro_Controller");
    while !run.vm.removed(intro) {
        assert!(run.steps < 3600, "the intro's end");
        stops.extend(run.step_play().unwrap());
    }
    assert_eq!(global(&run, "Levels_Completed"), Some(Value::Int(6)));
    let cali = run.vm.program().global_named("Cali_Intro").unwrap();
    assert!(run.vm.set_global(cali, Value::Int(1)));
    let v = guac_motion::seam::Vec3::from_array;
    let flynn = talk(&mut run, &mut stops, v(BY_FLYNN), |_| true);
    let change = run.world.level_change().cloned();
    println!("Flynn: {flynn:?}; the level change {change:?}");
    assert_eq!(flynn.asked.len(), 1, "his question: {flynn:?}");
    assert!(flynn.asked[0].yes, "{flynn:?}");
    assert_eq!(run.world.refused_level(), None);
    assert_eq!(
        change.expect("a level change").name,
        guacamole::level_210::LEVEL
    );
    assert!(
        stops.is_empty(),
        "{:#?}",
        stops.iter().map(ToString::to_string).collect::<Vec<_>>()
    );
}

/// openspec AS.2854: the hub after 210's end. With the seven story levels
/// through 210 done, 210 just done (as its level end leaves the run), the
/// village opens at stage 2 (`story_save::hub_stage`, 210 one of its
/// unlocks), and there Flynn's yes asks for the level after 210, 206: not
/// built, so refused with the TV's notice (`played_levels`, ledger
/// `unbuilt-door`), no level change, and the stand-in notice is 206's now,
/// not 210's. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn after_210_the_hub_is_stage_2_and_flynns_206_is_refused() {
    let stage = guacamole::story_save::hub_stage(1);
    assert_eq!(stage, "level_hub_2_stage_2");
    let (mut run, _found) = run_on_level(Mode::Play, &stage, setup(&[]));
    let definition = guacamole::story_save::definition(&run.vm, &run.world).expect("a definition");
    run.vm.native_first(definition);
    let mut village = None;
    let mut stops: Vec<_> = run
        .step_play_with(&mut |vm, id, _| {
            if id == definition {
                mark(vm, 7, true);
                // The seven marked hold one of the village's unlocks (210):
                // the Pause Controller's switch goes to stage 2.
                village = guacamole::story_save::village(vm);
            }
            Ok(())
        })
        .unwrap();
    stops.extend(run.step_play().unwrap());
    run.join().unwrap_or_else(|h| panic!("{h}"));
    assert_eq!(village.as_deref(), Some(stage.as_str()));
    assert_eq!(global(&run, "Levels_Completed"), Some(Value::Int(7)));
    let intro = run.placement("CS_Hub_Intro_Stage2");
    let joined = run.steps;
    while !run.vm.removed(intro) || cutscene_name(&run).is_some() {
        assert!(run.steps < joined + 18000, "the arrival never let him go");
        stops.extend(run.step_play().unwrap());
    }
    let v = guac_motion::seam::Vec3::from_array;
    let flynn = talk(&mut run, &mut stops, v(BY_FLYNN), |_| true);
    let after = run.steps;
    while cutscene_name(&run).is_some() || guacamole::anchors::scene_holds(&run.vm) {
        assert!(run.steps < after + 3000, "held after the refusal");
        stops.extend(run.step_play().unwrap());
    }
    let refused = run.world.refused_level().map(|(l, k)| (l.to_owned(), k));
    println!(
        "Flynn: {flynn:?}; refused {refused:?}; change {:?}",
        run.world.level_change()
    );
    assert_eq!(flynn.asked.len(), 1, "his question: {flynn:?}");
    assert!(flynn.asked[0].yes, "{flynn:?}");
    let (level, _) = refused.expect("Flynn's 206 refused");
    assert!(level.starts_with("level_206"), "{level}");
    assert!(!guacamole::played_levels::PLAYED.contains(&level.as_str()));
    assert_eq!(run.world.level_change(), None);
    assert!(run.world.level_end().is_none());
    assert!(
        stops.is_empty(),
        "{:#?}",
        stops.iter().map(ToString::to_string).collect::<Vec<_>>()
    );
}

/// openspec AS.1125: Flynn's departure for level 205 (hub stage 1 with the
/// story past 201, `Levels_Completed` 3: his question asked from the same
/// spot, the scene `HS3 - Outro`) clones its sky and strike bolts at the
/// scene's two lightning objects and gives neither an end. Each lives
/// through `UI - Particle Remover`'s quarter second (both were taken off the
/// step they were made: the remover told a lightning by a `taper` the host
/// didn't answer), ends where its emitter's file places it (the ledger's
/// `lightning` reading) and is let go dark, its tint written to nothing.
/// Ends when the scene asks for its level, or fails once 1,500 steps pass
/// with no bolt made. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn flynns_departure_for_205_draws_its_sky_and_strike_bolts() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let (mut run, _found) = run_on_level(
        Mode::Play,
        HUB_1,
        Setup {
            lightning: true,
            ..setup(&[])
        },
    );
    let mut stops = Vec::new();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap());
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let intro = run.placement("CS_Intro_Controller");
    while !run.vm.removed(intro) {
        assert!(run.steps < 3600, "the intro's end");
        stops.extend(run.step_play().unwrap());
    }
    let v = guac_motion::seam::Vec3::from_array;
    talk(&mut run, &mut stops, v(BY_FLYNN), |_| true);
    talk(&mut run, &mut stops, v(BY_CALI), |_| false);
    let done = run
        .vm
        .program()
        .global_named("Levels_Completed")
        .expect("Levels_Completed");
    assert!(run.vm.set_global(done, Value::Int(3)));
    run.put(v(BY_FLYNN), 0.0);
    for _ in 0..10 {
        stops.extend(run.step_play().unwrap());
    }
    let sky_at = run.placed("201_Intro_LightningSky_Target").1;
    let strike_at = run.placed("201_Intro_LightningStrike_Target").1;
    /// One bolt: the step it was made, its last in play, its place, its end
    /// and the step its tint went dark.
    #[derive(Debug)]
    struct Bolt {
        made: u32,
        last: u32,
        at: [f32; 3],
        end: [f32; 3],
        dark: Option<u32>,
    }
    let mut bolts: std::collections::BTreeMap<u64, Bolt> = std::collections::BTreeMap::new();
    let (mut yes, mut scene) = (None, None);
    // Each step's screen fade (openspec AS.1251), as runs of one colour.
    let mut fades: Vec<(u32, u32, [u8; 4])> = Vec::new();
    while run.world.level_change().is_none() {
        let k = run.steps;
        talk_button(&mut run, yes.is_none() && k % 20 == 0);
        stops.extend(run.step_play().unwrap());
        if scene.is_none() {
            scene = cutscene_name(&run);
        }
        if let Some(p) = guacamole::prompt::up(&run.vm, &run.world) {
            run.with_host(|vm, host| guacamole::prompt::answer(vm, host, &p, true))
                .unwrap_or_else(|h| panic!("the answer: {h}"));
            yes = Some(run.steps);
        }
        for h in run.world.clones() {
            let Some(end) = run.world.untargeted_end(h) else {
                continue;
            };
            let at = run.world.actor(h).expect("in play").position.to_array();
            let b = bolts.entry(h).or_insert(Bolt {
                made: run.steps,
                last: run.steps,
                at,
                end,
                dark: None,
            });
            b.last = run.steps;
            if b.dark.is_none() && run.world.beam_tint(h) == Some([0; 4]) {
                b.dark = Some(run.steps);
            }
        }
        if let Some(c) = guacamole::screen_fade::screen_fade(&run.vm, &run.world) {
            match fades.last_mut() {
                Some((_, to, last)) if *last == c && *to + 1 == run.steps => *to = run.steps,
                _ => fades.push((run.steps, run.steps, c)),
            }
        }
        let since = yes.unwrap_or(run.steps);
        assert!(
            !bolts.is_empty() || run.steps < since + 1500,
            "no bolt 1,500 steps after the yes ({yes:?})"
        );
        assert!(run.steps < 9000, "the departure's end");
    }
    println!(
        "scene {scene:?}, yes at {yes:?}, the level change at {}: {bolts:?}",
        run.steps
    );
    // The scene is the 205 departure's; the level it asks for is the one
    // Flynn's start read off the stage then (201), before the run wrote 3.
    assert_eq!(scene.as_deref(), Some("HS3 - Outro"));
    let bolts: Vec<_> = bolts.into_values().collect();
    assert_eq!(bolts.len(), 2, "{bolts:?}");
    let want = [
        (sky_at, [-25.912_95, 8.877_425, 29.602_922]),
        (strike_at, [-25.912_95, -6.518_148, 19.183_668]),
    ];
    for (b, (want_at, want_end)) in bolts.iter().zip(want) {
        assert!(v(b.at).distance(want_at) < 0.01, "made at {:?}", b.at);
        assert!(v(b.end).distance(v(want_end)) < 0.01, "ends at {:?}", b.end);
        let lived = b.last - b.made + 1;
        assert!((15..=60).contains(&lived), "in play {lived} steps");
        let dark = b.dark.expect("let go dark") - b.made;
        assert!(dark <= 8, "dark {dark} steps after it's made");
    }
    // openspec AS.1251: the scene whites the screen at each bolt, at alpha
    // 100 within a few steps of the sky bolt and 200 of the strike, each a
    // flash of under 5 steps (its 0.01 s in, its hold, 0.01 s out: 3 and 4
    // steps headless); the rest of its fades go to black and back.
    println!("fades (first step, last step, colour): {fades:?}");
    for (b, alpha) in bolts.iter().zip([100, 200]) {
        let flash: Vec<_> = fades
            .iter()
            .filter(|(from, _, c)| {
                c[..3] == [255, 255, 255] && from.abs_diff(b.made) <= 4 && c[3] == alpha
            })
            .collect();
        assert_eq!(
            flash.len(),
            1,
            "white at {alpha} by the bolt made at {}: {fades:?}",
            b.made
        );
        let (from, to, _) = flash[0];
        assert!(to - from < 4, "a flash, not a fade: {from}-{to}");
    }
    assert!(
        stops.is_empty(),
        "{:#?}",
        stops.iter().map(ToString::to_string).collect::<Vec<_>>()
    );
    println!(
        "{:.1} s; load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// The AS.125 review: Cali's challenge question answered yes by one player
/// asks for her challenges' screen, which the TV answers with nothing
/// shown and a line in the log (AS.453, once), then pauses the game at 0 until that screen's stream reads
/// unloaded, so the portal rests meanwhile: a step, the stream never asked
/// for, and the portal answers again, never left deaf on the hub. Nothing
/// stops.
#[test]
#[ignore = "reads the Giants dump"]
fn calis_yes_leaves_the_portal_answering() {
    use guacamole::scripts::portal_suspended;
    println!("load at start: {}", load());
    let (mut run, _found) = run_on_level(Mode::Play, HUB_1, setup(&[]));
    let mut stops = Vec::new();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap());
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let intro = run.placement("CS_Intro_Controller");
    while !run.vm.removed(intro) {
        assert!(run.steps < 3600, "the intro's end");
        stops.extend(run.step_play().unwrap());
    }
    assert!(!portal_suspended(&run.vm), "the portal answers in play");
    let v = guac_motion::seam::Vec3::from_array;
    talk(&mut run, &mut stops, v(BY_FLYNN), |_| true);
    let cali = talk(&mut run, &mut stops, v(BY_CALI), |_| true);
    let [asked] = cali.asked.as_slice() else {
        panic!("one question: {cali:?}");
    };
    assert_eq!(asked.id.as_deref(), Some("03_Cali_WantToTry?"), "{cali:?}");
    assert!(asked.yes, "{cali:?}");
    let mut rested = cali.rested.clone();
    for _ in 0..600 {
        stops.extend(run.step_play().unwrap());
        if portal_suspended(&run.vm) {
            rested.push(run.steps);
        }
    }
    println!(
        "Cali: {cali:?}; the portal rested {} steps ({:?}..{:?})",
        rested.len(),
        rested.first(),
        rested.last()
    );
    assert!(!rested.is_empty(), "her yes paused the game");
    // openspec AS.453: her yes asked for the Heroic Challenges, logged as
    // not built, once (Flynn's yes asked for no screen).
    assert_eq!(
        run.world.unbuilt,
        [guacamole::prompt::UNBUILT[2].1],
        "what her yes asked for"
    );
    assert!(!portal_suspended(&run.vm), "the portal answers again");
    assert!(rested.len() < 60, "rested {} steps", rested.len());
    // The rest her pause made went with it (openspec AS.205).
    let vm_resting = (0u32..)
        .map_while(|id| run.vm.handle_of(id).map(|_| id))
        .filter(|&id| run.vm.resting(id))
        .count();
    assert_eq!(
        (run.world.resting_count(), vm_resting),
        (0, 0),
        "the hub still rests"
    );
    assert!(
        stops.is_empty(),
        "{:#?}",
        stops.iter().map(ToString::to_string).collect::<Vec<_>>()
    );
    println!("load at end: {}", load());
}

/// The object the program names `name`, on any of its units.
fn object_named(run: &Run, name: &str) -> Option<Value> {
    (0..8u16)
        .flat_map(|unit| (0..400_000u32).map(move |index| guac_script::Obj { unit, index }))
        .find(|o| run.vm.program().name_of(*o) == Some(name))
        .map(Value::Object)
}

/// openspec AU.27: level 214's end into the hub, its outro's level end
/// driven directly (214's end isn't reachable on foot yet): the original's
/// `Game - Level End` run on the game systems' placement naming the village
/// (`999_Level_Village`, what `214_Outro_IGC` names) is asked as the
/// level end asks it and resolved as the Pause Controller's switch resolves
/// it, to the hub stage one past the village unlocks done: stage 1 after
/// 214, stage 2 with level 210's adventure marked complete first. Nothing
/// stops.
#[test]
#[ignore = "reads the Giants dump"]
fn level_214s_end_takes_the_hero_to_the_stage_the_village_opens() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    for (done, stage) in [(0, HUB_1), (1, "level_hub_2_stage_2")] {
        let (mut run, _found) = run_on_level(Mode::Play, "level_214_tutotial_2", setup(&[]));
        let mut stops = Vec::new();
        for _ in 0..2 {
            stops.extend(run.step_play().unwrap());
        }
        run.join().unwrap_or_else(|h| panic!("{h}"));
        stops.extend(skip_214s_intro(&mut run));
        let village = object_named(&run, "999_Level_Village").expect("the village's string");
        let unlocks: Vec<Value> = global(&run, "level progression data")
            .and_then(|d| run.vm.field(d, "village unlocks"))
            .and_then(|s| run.vm.set(s).map(<[_]>::to_vec))
            .expect("the village unlocks");
        assert_eq!(unlocks.len(), 3, "levels 210, 202 and 211");
        let titles: Vec<Option<String>> = unlocks
            .iter()
            .map(|ad| {
                let t = run.vm.field(*ad, "title").map(|t| run.vm.value(t));
                match t {
                    Some(Value::Object(o)) => run.vm.program().name_of(o).map(str::to_owned),
                    _ => None,
                }
            })
            .collect();
        println!("the village unlocks: {titles:?}");
        for ad in unlocks.iter().take(done) {
            assert!(run.vm.set_field(*ad, "complete", Value::Int(2)));
        }
        let gs = run
            .with_host(|vm, host| guacamole::scripts::running(vm, host.world, "GameSystems.ai"))
            .expect("the game systems");
        run.with_host(|vm, host| {
            vm.call_for(
                gs,
                "Game - Level End",
                &[("load to level", village)],
                &[],
                host,
            )
        })
        .unwrap_or_else(|h| panic!("the level end: {h}"));
        let asked = run.steps;
        while run.world.level_change().is_none() {
            assert!(
                run.steps < asked + 300,
                "no level change by step {}",
                run.steps
            );
            stops.extend(run.step_play().unwrap());
        }
        let change = run.world.level_change().cloned().unwrap();
        let end = run.world.level_end().cloned();
        println!(
            "{done} done: asked at {asked}, changed at {}: {change:?}; the level end {end:?}",
            run.steps
        );
        assert_eq!(change.name, stage, "{done} done");
        let end = end.expect("the level end");
        assert_eq!(end.string.as_deref(), Some("999_Level_Village"));
        assert_eq!(end.value, village);
        assert!(
            stops.is_empty(),
            "{:#?}",
            stops.iter().map(ToString::to_string).collect::<Vec<_>>()
        );
    }
    println!(
        "{:.1} s; load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// The stick held so he walks toward `to` as the view lies.
fn stick_toward(run: &Run, to: guac_motion::seam::Vec3) -> guac_motion::stick::Stick {
    let at = run.hero().pivot;
    let want = (to.x - at.x).atan2(to.z - at.z).to_degrees();
    let d = (want - run.bench.view).to_radians();
    let raw = |a: f32| {
        if a.abs() < 1e-4 {
            0.0
        } else {
            a.signum()
                * (guac_motion::stick::DEAD_ZONE + (1.0 - guac_motion::stick::DEAD_ZONE) * a.abs())
        }
    };
    guac_motion::stick::Stick::new(raw(-d.sin()), raw(d.cos()))
}

/// The hero set down `from` and held walking straight at `name` for 3 s:
/// how near across the ground his pivot came, and whether he came out the
/// far side.
fn walk_into(
    run: &mut Run,
    stops: &mut Vec<guac_script::Halt>,
    name: &str,
    from: guac_motion::seam::Vec3,
) -> (f32, bool) {
    run.put(from, 0.0);
    let them = run.at(name);
    let flat = |v: guac_motion::seam::Vec3| guac_motion::seam::Vec3::new(v.x, 0.0, v.z);
    let start = flat(them) - flat(from);
    let mut closest = start.length();
    for _ in 0..180 {
        let stick = stick_toward(run, them);
        run.bench.pads[0] = guacamole::script_engine::Pad {
            stick,
            actions: [false; 4],
            connected: true,
        };
        stops.extend(run.step_play().unwrap());
        closest = closest.min(flat(them).distance(flat(run.hero().pivot)));
    }
    run.bench.pads[0].stick = guac_motion::stick::Stick::new(0.0, 0.0);
    let end = flat(them) - flat(run.hero().pivot);
    (closest, end.dot(start) < 0.0)
}

/// Who should be on each stage at its floor (`Levels_Completed` 2, 7, 14,
/// 16), and who has taken itself off by then.
const STAGE_PEOPLE: [(&[&str], &[&str]); 4] = [
    (
        &[
            "Flynn",
            "Cali",
            "Persephone",
            "Auric",
            "CS_Auric",
            "Hatterson",
            "Breakstone",
            "Background_Fairy",
            "MabuRepairGuy1",
            "MabuRepairGuy2",
            "MabuRepairGuy3",
            "MabuWalker1",
            "MabuWalker2",
        ],
        &["Ermit", "Brock"],
    ),
    (
        &[
            "Flynn",
            "Cali",
            "Persephone",
            "Auric",
            "Hatterson",
            "Dreadbeard",
            "Ermit",
            "Brock",
            "Wilikin_Girl_01",
            "Background_Fairy",
        ],
        &["Mabu_Repairer", "Barnsy"],
    ),
    (
        &[
            "Flynn",
            "Cali",
            "Persephone",
            "Auric",
            "Hatterson",
            "Dreadbeard",
            "Ermit",
            "Brock",
        ],
        &[],
    ),
    (
        &[
            "Flynn",
            "Cali",
            "Persephone",
            "Auric",
            "Hatterson",
            "Dreadbeard",
            "Ermit",
            "Brock",
        ],
        &[],
    ),
];

/// openspec AU.34: every hub stage with its people on the TV's listing:
/// each stage's stand where their scripts stand them, drawn on models of the
/// level's and solid where their scripts say, those a stage's count takes
/// off gone; a talk with each that has one ends, the store's yes shows
/// nothing and takes nothing from the next talk, Persephone's upgrade menu
/// backs out to its no, and Flynn still talks after them all. The hero
/// walking at Flynn and at Cali stops on them. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn every_hub_stages_people_stand_talk_and_stop_the_hero() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    for ((stage, intro), (here, gone)) in STAGES.into_iter().zip(STAGE_PEOPLE) {
        let (mut run, _found) = run_on_level(Mode::Play, stage, setup(&[]));
        let mut stops = Vec::new();
        for _ in 0..2 {
            stops.extend(run.step_play().unwrap());
        }
        run.join().unwrap_or_else(|h| panic!("{stage}: {h}"));
        let intro = run.placement(intro);
        while !run.vm.removed(intro) {
            assert!(run.steps < 3600, "{stage}: the intro's end");
            stops.extend(run.step_play().unwrap());
        }
        for _ in 0..30 {
            stops.extend(run.step_play().unwrap());
        }
        let skinned: Vec<String> = skinned_models_of(stage)
            .into_iter()
            .map(|(path, _)| path)
            .collect();
        let placed = |run: &Run, name: &str| {
            run.files
                .placed
                .iter()
                .find(|p| p.obj.unit == LEVEL && p.name == name)
                .unwrap_or_else(|| panic!("{stage}: {name}'s placement"))
                .clone()
        };
        for name in here {
            let (h, _) = run.placed(name);
            let id = run.vm.placement_of(h).expect("run");
            assert!(!run.vm.removed(id), "{stage}: {name} is here");
            assert!(run.world.people().contains(&h), "{stage}: {name}");
            assert!(!run.vm.inert().contains(&h), "{stage}: {name} runs");
            let model = placed(&run, name).model.expect("a model");
            assert!(skinned.contains(&model), "{stage}: {name}'s {model}");
        }
        for name in gone {
            let id = run.placement(name);
            assert!(run.vm.removed(id), "{stage}: {name} took itself off");
        }
        // Every stage's utilities controller takes him off at its STARTUP,
        // and it's off the TV's listing (AS.138): no person of the TV's.
        let (orbit, _) = run.placed("Hatterson(Orbit)");
        assert!(!run.world.people().contains(&orbit), "{stage}: the orbit's");
        // A talk with each that has one, the stores and the arena said yes.
        let mut talks = Vec::new();
        for (name, yes) in [
            ("Auric", true),
            ("Hatterson", true),
            ("Persephone", false),
            ("Brock", true),
            ("Ermit", false),
            ("Dreadbeard", true),
            ("Cali", true),
        ] {
            if !here.contains(&name) {
                continue;
            }
            let at = guac_motion::seam::Vec3::from_array(placed(&run, name).position);
            let t = talk(
                &mut run,
                &mut stops,
                at + guac_motion::seam::Vec3::new(1.5, 0.5, 1.5),
                |_| yes,
            );
            println!("{stage}: {name}: {t:?}");
            assert!(t.cutscene.is_some(), "{stage}: {name} talks: {t:?}");
            assert!(t.ended.is_some(), "{stage}: {name}'s talk ends: {t:?}");
            talks.push(t);
            // The card game's yes reads as a game quit: his quit scene, and
            // his talk back (a game left waiting on, it never came).
            if name == "Dreadbeard" {
                let id = run.placement(name);
                for yes in [true, false] {
                    while run.vm.behaviour(id) != Some("wait for player") {
                        assert!(run.steps < 20_000, "{stage}: the game's quit");
                        stops.extend(run.step_play().unwrap());
                    }
                    let again = talk(
                        &mut run,
                        &mut stops,
                        at + guac_motion::seam::Vec3::new(1.5, 0.5, 1.5),
                        |_| yes,
                    );
                    println!("{stage}: {name} again: {again:?}");
                    assert!(again.cutscene.is_some(), "{stage}: {again:?}");
                    assert!(again.ended.is_some(), "{stage}: {again:?}");
                }
                // The card game's streams link beside every stage (openspec
                // AS.364), and the TV's quit asks none of them: no game is
                // counted won in play (AS.364's review).
                // The card game's own (every hat links too since AS.2105).
                assert_eq!(
                    run.world
                        .card_streams
                        .units
                        .iter()
                        .filter(|(a, _)| !guacamole::hats::is_hat(a))
                        .count(),
                    guacamole::card_game::STREAMS.len() + guacamole::card_game::stones().len(),
                    "{stage}"
                );
                assert!(
                    run.world.card_streams.joined.is_empty(),
                    "{stage}: {:?}",
                    run.world.card_streams.joined
                );
            }
        }
        let branch = global(&run, "CutsceneMenu_LastPickedBranch");
        println!("{stage}: the last menu's branch {branch:?}");
        // The stores' yes took nothing from the talk button.
        let by_flynn = run.at("Flynn") + guac_motion::seam::Vec3::new(1.5, 0.5, -2.5);
        let flynn = talk(&mut run, &mut stops, by_flynn, |_| false);
        println!("{stage}: Flynn after them: {flynn:?}");
        assert!(flynn.cutscene.is_some(), "{stage}: {flynn:?}");
        assert!(flynn.ended.is_some(), "{stage}: {flynn:?}");
        // His solid and Cali's in the bench, and each stops him.
        for (name, from) in [
            ("Flynn", guac_motion::seam::Vec3::new(0.0, 0.0, -6.0)),
            ("Cali", guac_motion::seam::Vec3::new(6.0, 0.0, 0.0)),
        ] {
            let (h, _) = run.placed(name);
            assert!(
                run.world.creature_bodies().iter().any(|b| b.0 == h),
                "{stage}: {name}'s solid"
            );
            let at = run.at(name) + from;
            let (closest, through) = walk_into(&mut run, &mut stops, name, at);
            println!(
                "{stage}: into {name}: {closest:.3} m at the closest, through {through}, from {at:?} to {:?}, cs {:?}",
                run.hero().pivot,
                cutscene_name(&run)
            );
            assert!(!through, "{stage}: through {name}");
            assert!(closest > 1.0, "{stage}: {closest} m from {name}");
        }
        assert!(stops.is_empty(), "{stage}: {stops:#?}");
    }
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// Each stage and the story adventures done it can stand at (openspec
/// AS.130): the hub's unlocks open a stage at 7, 14 and 16.
const COUNTS: [(usize, std::ops::RangeInclusive<usize>); 4] =
    [(0, 2..=6), (1, 7..=13), (2, 14..=15), (3, 16..=16)];

/// The exterior zone the definition picks at each count of adventures done
/// (AS.130's runs): the level last done's, as its sky out past the ship.
fn exterior_at(done: usize) -> i32 {
    match done {
        2 => 201,
        3 => 205,
        4..=6 => 208,
        7..=8 => 206,
        9..=10 => 203,
        11..=13 => 200,
        14..=15 => 202,
        _ => 208,
    }
}

/// The first `done` story adventures marked complete on `vm`, as the title's
/// fill leaves them, the last at 2 when `just` (a level end just marked it).
fn mark(vm: &mut guac_script::Vm, done: usize, just: bool) {
    let g = vm.program().global_named("level progression data").unwrap();
    let progression = vm.global(g).unwrap();
    let set = vm.field(progression, "story adventures").unwrap();
    let adventures = vm.set(set).unwrap().to_vec();
    assert!(adventures.len() >= done, "{}", adventures.len());
    for (i, ad) in adventures.iter().take(done).enumerate() {
        let complete = if just && i + 1 == done { 2 } else { 1 };
        vm.set_field(vm.value(*ad), "complete", Value::Int(complete));
    }
}

/// What a stage came to at a count.
#[derive(Debug)]
struct AtCount {
    completed: Option<Value>,
    first_time: Option<Value>,
    zone: Option<Value>,
    sky: Vec<String>,
    began: Option<(u32, Option<String>)>,
    gone: Option<u32>,
    at: guac_motion::seam::Vec3,
    stops: Vec<String>,
}

/// `stage` run with `done` adventures done ahead of its definition: joined,
/// its intro played to its hand-over, 30 steps on.
fn at_count(stage: usize, done: usize, just: bool, scripts: &'static [&'static str]) -> AtCount {
    let (name, intro) = STAGES[stage];
    let (mut run, _found) = run_on_level(Mode::Play, name, setup(scripts));
    let intro = run.placement(intro);
    let definition = guacamole::story_save::definition(&run.vm, &run.world).expect("a definition");
    run.vm.native_first(definition);
    let mut stops: Vec<_> = run
        .step_play_with(&mut |vm, id, _| {
            if id == definition {
                mark(vm, done, just);
            }
            Ok(())
        })
        .unwrap();
    stops.extend(run.step_play().unwrap());
    run.join().unwrap_or_else(|h| panic!("{name}: {h}"));
    let joined = run.steps;
    let (mut began, mut gone) = (None, None);
    while gone.is_none() && run.steps < joined + 18000 {
        stops.extend(run.step_play().unwrap());
        if began.is_none() && cutscene_name(&run).is_some() {
            began = Some((run.steps, cutscene_name(&run)));
        }
        if run.vm.removed(intro) {
            gone = Some(run.steps);
        }
    }
    for _ in 0..30 {
        stops.extend(run.step_play().unwrap());
    }
    AtCount {
        completed: global(&run, "Levels_Completed"),
        first_time: global(&run, "First_Time_Here"),
        zone: zone(&run),
        sky: skies(&run).into_iter().map(|s| s.0).collect(),
        began,
        gone,
        at: run.hero().pivot,
        stops: stops.iter().map(ToString::to_string).collect(),
    }
}

/// openspec AS.130: `stage` at every count its saves can hold, the last
/// adventure just done and not: the definition counts what the save holds,
/// the intro plays and hands him over where every stage does, the exterior
/// zone is the one the definition picks for the count, nothing stops.
fn stage_at_every_count(stage: usize) {
    let (_, counts) = &COUNTS[stage];
    let name = STAGES[stage].0;
    println!("load at start: {}", load());
    let handed = guac_motion::seam::Vec3::from_array(HANDED_OVER);
    let flat = |v: guac_motion::seam::Vec3| guac_motion::seam::Vec3::new(v.x, 0.0, v.z);
    for done in counts.clone() {
        for just in [false, true] {
            let c = at_count(stage, done, just, &[]);
            println!("{name} at {done}, just {just}: {c:?}");
            assert_eq!(c.completed, Some(Value::Int(done as i32)), "{name} {done}");
            assert_eq!(
                c.first_time,
                Some(Value::Int(i32::from(just))),
                "{name} {done}: the scene for the adventure just done"
            );
            assert!(c.began.is_some(), "{name} {done}: no intro");
            assert_eq!(c.zone, Some(Value::Int(exterior_at(done))), "{name} {done}");
            assert!(
                c.sky.len() == 1 && c.sky[0].ends_with(&exterior_at(done).to_string()),
                "{name} {done}: the zone's sky alone: {:?}",
                c.sky
            );
            assert!(c.gone.is_some(), "{name} {done}: no hand-over");
            assert!(
                flat(c.at).distance(flat(handed)) < 0.05,
                "{name} {done}: handed over at {:?}",
                c.at
            );
            assert!(c.stops.is_empty(), "{name} {done}: {:#?}", c.stops);
        }
    }
    println!("load at end: {}", load());
}

#[test]
#[ignore = "reads the Giants dump"]
fn hub_stage_1_at_every_count() {
    stage_at_every_count(0);
}

#[test]
#[ignore = "reads the Giants dump"]
fn hub_stage_2_at_every_count() {
    stage_at_every_count(1);
}

#[test]
#[ignore = "reads the Giants dump"]
fn hub_stage_3_at_every_count() {
    stage_at_every_count(2);
}

#[test]
#[ignore = "reads the Giants dump"]
fn hub_stage_4_at_every_count() {
    stage_at_every_count(3);
}

/// openspec AS.130: a story scene's movie: the Hermit's scene after level 201
/// reaches its movie scene and hands the cinematic to the TV's player by the
/// disc's name, waits there while it plays, and goes on the step it's over,
/// its fader cleaned up; with no player (every other test here) it passes
/// straight on.
#[test]
#[ignore = "reads the Giants dump"]
fn the_hermits_scene_waits_on_its_movie() {
    use guacamole::scripts::{MovieEnd, MovieState};
    println!("load at start: {}", load());
    let (mut run, _found) = run_on_level(Mode::Play, HUB_1, setup(&[]));
    run.world.plays_movies = true;
    let definition = story_save::definition(&run.vm, &run.world).expect("a definition");
    run.vm.native_first(definition);
    let mut stops = run
        .step_play_with(&mut |vm, id, _| {
            if id == definition {
                mark(vm, 3, true);
            }
            Ok(())
        })
        .unwrap();
    stops.extend(run.step_play().unwrap());
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let mut waited = 0;
    while run.world.level_end_movie().is_none() {
        stops.extend(run.step_play().unwrap());
        waited += 1;
        assert!(waited < 6000, "no movie by step {}", run.steps);
    }
    let scene = scene_of(&run);
    let movie = run.world.level_end_movie().unwrap();
    println!("{movie:?} at {scene:?} after {waited} steps");
    assert_eq!(movie.name, "fmv03");
    assert_eq!(movie.state, MovieState::Queued);
    for _ in 0..300 {
        stops.extend(run.step_play().unwrap());
    }
    assert_eq!(scene_of(&run), scene, "held on it while it plays");
    // The AS.125 review: the movie's pause rests the portal while it plays
    // and lifts with it, so the hub's portal is never left deaf.
    let resting = guacamole::scripts::portal_suspended(&run.vm);
    run.world.movie_over(MovieEnd::Finished);
    for _ in 0..60 {
        stops.extend(run.step_play().unwrap());
    }
    assert_ne!(scene_of(&run), scene, "on past it");
    assert!(run.world.level_end_movie().is_none(), "over and let go");
    println!(
        "the portal rested under the movie: {resting}; after it: {}",
        guacamole::scripts::portal_suspended(&run.vm)
    );
    assert!(
        !guacamole::scripts::portal_suspended(&run.vm),
        "the portal answers after it"
    );
    println!("load at end: {}", load());
    assert!(stops.is_empty(), "{stops:#?}");
}

/// The save words and values a fresh `HUB_1` run's scripts define, with the
/// first `done` adventures of its list marked done.
fn save_with(done: usize) -> (Layout, Vec<i32>, Vec<i32>, SaveValues) {
    let (mut run, _found) = run_on_level(Mode::Play, HUB_1, setup(&[]));
    for _ in 0..2 {
        run.step_play().unwrap();
    }
    let layout = Layout::read(&run.vm).expect("the save's layout");
    let (mut slot, header) = (
        story_save::words_of(&run.vm, File::Slot).unwrap(),
        story_save::words_of(&run.vm, File::Header).unwrap(),
    );
    let mut params = layout.decode(File::Slot, &slot);
    params.extend(layout.decode(File::Header, &header));
    for flag in params.get_mut("level flags").unwrap().iter_mut().take(done) {
        *flag |= 1;
    }
    layout.encode(File::Slot, &params, &mut slot);
    let values = SaveValues {
        params,
        adventures: layout.adventures.clone(),
    };
    (layout, slot, header, values)
}

/// `session`'s run on `HUB_1` to its first step, the title's part in its
/// definition's place as the TV's first walk makes it, then the adventures
/// at `just` marked just done there, as a `test-hooks` build's
/// `GUAC_TEST_JUST_DONE` marks them on a resume.
fn titled_step(session: &mut Session, just: &[usize]) -> Run {
    let (mut run, _found) = run_on_level(Mode::Play, HUB_1, setup(&[]));
    let definition = story_save::definition(&run.vm, &run.world).expect("a definition");
    run.vm.native_first(definition);
    let id = run.world.run();
    run.step_play_with(&mut |vm, at, host| {
        if at == definition {
            assert!(story_save::title(vm, host, session, id)?, "the save read");
            assert_eq!(story_save::mark_just_done(vm, just), just.len());
        }
        Ok(())
    })
    .unwrap();
    run
}

/// openspec AS.130: what a save holds reaches the hub's definition. A stored
/// save past level 201 counts three, the exterior zone and sky the third
/// count's, and no first visit; the words a run carries on from a level end
/// that just finished 201 count the same as a first visit. A run with no
/// title ahead of its definition (the walk this replaced) counts none, held
/// at the stage's floor, which is what Flynn's offer went by.
#[test]
#[ignore = "reads the Giants dump"]
fn a_save_past_level_201_reaches_the_hubs_definition() {
    println!("load at start: {}", load());
    let (layout, slot, header, values) = save_with(3);
    let id = layout.id();

    let mut stored = Session::new(Some("host".into()));
    stored.stored = Some((id.clone(), values.clone()));
    let mut run = titled_step(&mut stored, &[]);
    assert_eq!(stored.report.start.as_deref(), Some("stored"));
    assert_eq!(global(&run, "Levels_Completed"), Some(Value::Int(3)));
    assert_eq!(global(&run, "First_Time_Here"), Some(Value::Int(0)));
    assert_eq!(global(&run, "Current Exterior Zone"), Some(Value::Int(205)));
    for _ in 0..30 {
        assert_eq!(run.step_play().unwrap().len(), 0);
    }
    assert_eq!(zone(&run), Some(Value::Int(205)));

    let mut carried = Session::new(Some("host".into()));
    carried.live = Some(Live {
        layout: id.clone(),
        slot,
        header,
        just_done: vec![2],
    });
    let mut run = titled_step(&mut carried, &[]);
    assert_eq!(carried.report.start.as_deref(), Some("carried"));
    assert_eq!(global(&run, "Levels_Completed"), Some(Value::Int(3)));
    assert_eq!(global(&run, "First_Time_Here"), Some(Value::Int(1)));
    // The stored save with level 201 marked just done, as the `test-hooks`
    // key asks a resume: the carried words' count and first visit.
    let mut marked = Session::new(Some("host".into()));
    marked.stored = Some((id, values));
    let resumed = titled_step(&mut marked, &[2]);
    assert_eq!(marked.report.start.as_deref(), Some("stored"));
    assert_eq!(global(&resumed, "Levels_Completed"), Some(Value::Int(3)));
    assert_eq!(global(&resumed, "First_Time_Here"), Some(Value::Int(1)));
    // The start's rest makes no second title: what it carried stays what the
    // run started from.
    {
        let mut spawn = guacamole::scripts::headless_spawner(1 << 50);
        let mut engine = guacamole::script_engine::NoEngine;
        let mut host = guacamole::scripts::WorldHost {
            world: &mut run.world,
            engine: &mut engine,
            generator: &mut run.generator,
            spawn: &mut spawn,
        };
        story_save::serve(&mut run.vm, &mut host, &mut carried, HUB_1)
            .unwrap_or_else(|h| panic!("{h}"));
    }
    assert_eq!(carried.report.start.as_deref(), Some("carried"));

    // Without the title ahead of it the definition counts nothing.
    let (mut run, _found) = run_on_level(Mode::Play, HUB_1, setup(&[]));
    run.step_play().unwrap();
    assert_eq!(global(&run, "Levels_Completed"), Some(Value::Int(2)));
    println!("load at end: {}", load());
}

/// openspec AS.269: hub stage 2's Persephone, made anew at every wake on the
/// original's rule (AS.233), flies in again from where her STARTUP sets her
/// down about her landing, by the facing she wakes with. Her first landing
/// leaves her a few degrees off her file's facing (177 against 180), and
/// from there her circle about its pivot passes 1.2 m inside her landing,
/// where the 3 degree check toward it never passes. A placement made anew
/// takes its file's turns (`ScriptWorld::made_anew`), so every flight
/// lands, from the pivot on either side (the draw takes each over ten
/// wakes).
#[test]
#[ignore = "reads the Giants dump"]
fn a_persephone_woken_anew_lands_from_either_side() {
    let stage = "level_hub_2_stage_2";
    let (mut run, _) = run_on_level(
        Mode::Play,
        stage,
        Setup {
            wake: Wake::Every,
            ..setup(&[])
        },
    );
    for _ in 0..2 {
        run.step_play().unwrap();
    }
    run.join().unwrap_or_else(|h| panic!("{stage}: {h}"));
    let intro = run.placement("CS_Hub_Intro_Stage2");
    while !run.vm.removed(intro) {
        run.step_play().unwrap();
    }
    let id = run.placement("Persephone");
    let (me, home) = run.placed("Persephone");
    let far = run
        .files
        .placed
        .iter()
        .filter(|p| p.obj.unit == LEVEL)
        .map(|p| guac_motion::seam::Vec3::from_array(p.position))
        .max_by(|a, b| a.distance(home).total_cmp(&b.distance(home)))
        .unwrap();
    let mut sides = std::collections::BTreeSet::new();
    for cycle in 0..10 {
        // Away until she sleeps, back until she flies.
        run.put(far + guac_motion::seam::Vec3::new(0.0, 0.5, 0.0), 0.0);
        for _ in 0..30 {
            run.step_play().unwrap();
        }
        run.put(home + guac_motion::seam::Vec3::new(1.5, 0.5, 1.5), 0.0);
        let mut flew = None;
        let mut landed = None;
        for k in 0..3000u32 {
            run.step_play().unwrap();
            let flying = run.vm.behaviour(id) == Some("flyin");
            if flew.is_none() && flying {
                flew = Some(k);
                // The pivot is east or west of her: the facing it sets.
                sides.insert(run.world.actor(me).unwrap().angles.facing > 180.0);
            }
            if flew.is_some() && !flying {
                landed = Some(k);
                break;
            }
        }
        println!("wake {cycle}: flies in at step {flew:?}, lands at {landed:?}");
        assert!(flew.is_some(), "wake {cycle}: she flies in again");
        assert!(landed.is_some(), "wake {cycle}: she lands");
    }
    assert_eq!(sides.len(), 2, "both sides were flown: {sides:?}");
}

/// What Dreadbeard's win came to on hub stage 2 ([`dreadbeards_win`]): the
/// steps from his entering `wait for 2d sprites to be ready` to his leaving
/// it (none if he never did), the behaviour after it, the reward macro the
/// sprite stream sets, the card streams' joins and every stop.
struct Win {
    waited: Option<u32>,
    next: Option<String>,
    reward_macro: Option<Value>,
    joined: Vec<(&'static str, usize)>,
    stops: Vec<guac_script::Halt>,
}

/// The longest the reward sprites may keep him waiting (the box's bound):
/// the stream asked the step he enters the wait, joined at that step's end
/// and its STARTUP run the next.
const SPRITES_READY: u32 = 60;

/// Hub stage 2's intro played, the hero set by Dreadbeard and his talk
/// button pressed until the game's question, answered yes as the TV's modal
/// answers it; the step he enters `play the game` his `win val` is written
/// 1 by the test (a won game: the TV's own answer stays the quit, openspec
/// AS.342's probe), and the run goes on until he has left `wait for 2d
/// sprites to be ready` or `hold` steps have passed in it.
fn dreadbeards_win(no_card_streams: bool, hold: u32) -> Win {
    let (stage, intro) = STAGES[1];
    let (mut run, _found) = run_on_level(
        Mode::Play,
        stage,
        Setup {
            no_card_streams,
            ..setup(&[])
        },
    );
    let mut stops = Vec::new();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap());
    }
    run.join().unwrap();
    let intro = run.placement(intro);
    while !run.vm.removed(intro) {
        assert!(run.steps < 3600, "the intro's end");
        stops.extend(run.step_play().unwrap());
    }
    for _ in 0..30 {
        stops.extend(run.step_play().unwrap());
    }
    let id = run.placement("Dreadbeard");
    let at = guac_motion::seam::Vec3::from_array(
        run.files
            .placed
            .iter()
            .find(|p| p.obj.unit == LEVEL && p.name == "Dreadbeard")
            .expect("his placement")
            .position,
    );
    run.put(at + guac_motion::seam::Vec3::new(1.5, 0.5, 1.5), 0.0);
    for _ in 0..10 {
        stops.extend(run.step_play().unwrap());
    }
    const WAIT: &str = "wait for 2d sprites to be ready";
    let (mut won, mut read, mut entered, mut left) = (false, 0, None, None);
    for k in 0..6000u32 {
        let free = cutscene_name(&run).is_none();
        talk_button(&mut run, !won && free && k % 20 == 0);
        stops.extend(run.step_play().unwrap());
        if let Some(p) = guacamole::prompt::up(&run.vm, &run.world) {
            read += 1;
            if read >= READING {
                read = 0;
                let answered = run
                    .with_host(|vm, host| guacamole::prompt::answer(vm, host, &p, true))
                    .unwrap_or_else(|h| panic!("the answer: {h}"));
                assert!(answered);
            }
        }
        let b = run.vm.behaviour(id).map(str::to_owned);
        if !won && b.as_deref() == Some("play the game") {
            assert!(run.vm.set_local(id, "win val", Value::Int(1)));
            won = true;
        }
        match (entered, b.as_deref()) {
            (None, Some(WAIT)) => entered = Some(run.steps),
            (Some(_), Some(WAIT)) => {}
            (Some(e), _) => {
                left = Some((run.steps - e, b.clone()));
                break;
            }
            (None, _) => {}
        }
        if entered.is_some_and(|e| run.steps - e >= hold) {
            break;
        }
    }
    talk_button(&mut run, false);
    assert!(
        entered.is_some(),
        "his win's loot reached the sprites' wait"
    );
    let reward_macro = global(&run, "Game Systems").and_then(|gs| {
        run.vm
            .field(gs, "reward card sprite macro")
            .map(|v| run.vm.value(v))
    });
    println!(
        "Dreadbeard's win (card streams {}): entered the wait at {entered:?}, left {left:?}, reward macro {reward_macro:?}, joined {:?}, streams asked {:?}, steps {}",
        !no_card_streams, run.world.card_streams.joined, run.world.streams, run.steps
    );
    Win {
        waited: left.as_ref().map(|(n, _)| *n),
        next: left.and_then(|(_, b)| b),
        reward_macro,
        joined: run.world.card_streams.joined.clone(),
        stops,
    }
}

/// openspec AS.364: the card game's streams linked beside hub stage 2,
/// which places Dreadbeard running: his won game's loot asks for the reward
/// card's sprites (`misc/CardGame_2dSprites_Streamed`), the stream's two
/// running placements join the run at that step's end, its startup sets the
/// reward macro, and he passes `wait for 2d sprites to be ready` inside
/// [`SPRITES_READY`] steps to `wait for loot theatrics`, nothing stopped.
/// Without the streams (an extract without their part) the same win waits
/// out the 600 steps held, the macro unset, as AS.342's probe found.
#[test]
#[ignore = "reads the Giants dump"]
fn dreadbeards_win_passes_the_reward_sprites_with_the_card_streams() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let win = dreadbeards_win(false, 600);
    let waited = win.waited.expect("he left the sprites' wait");
    assert!(
        waited <= SPRITES_READY,
        "{waited} steps in the sprites' wait"
    );
    assert_eq!(win.next.as_deref(), Some("wait for loot theatrics"));
    assert!(
        matches!(win.reward_macro, Some(v) if v != Value::Null),
        "{:?}",
        win.reward_macro
    );
    assert_eq!(win.joined, [(guacamole::card_game::SPRITES, 2)]);
    assert!(win.stops.is_empty(), "{:#?}", win.stops);
    let bare = dreadbeards_win(true, 600);
    assert_eq!(bare.waited, None, "no stream: he waits it out");
    assert_eq!(bare.reward_macro, Some(Value::Null));
    assert!(bare.joined.is_empty());
    assert!(bare.stops.is_empty(), "{:#?}", bare.stops);
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// Each operand an op names, as a list.
fn operands_of(ins: &guac_script::Ins) -> Vec<guac_script::OperandId> {
    use guac_script::Ins;
    let all: Vec<Option<guac_script::OperandId>> = match ins {
        Ins::Parameter(p) => vec![p.rhs, p.index],
        Ins::UseMacro { np, index } | Ins::SetBehavior { np, index } => vec![*np, *index],
        Ins::SetValue { lhs, rhs } => vec![*lhs, *rhs],
        Ins::SetReference { lhs, rhs, index } => vec![*lhs, *rhs, *index],
        Ins::Inc { lhs } | Ins::Dec { lhs } => vec![*lhs],
        Ins::Reset { np } => vec![*np],
        Ins::CheckValue { lhs, rhs, .. }
        | Ins::CheckMembership { lhs, rhs, .. }
        | Ins::ChangeMembership { lhs, rhs, .. }
        | Ins::ForEach { lhs, rhs, .. }
        | Ins::FindSubSet { lhs, rhs, .. } => vec![*lhs, *rhs],
        Ins::CheckReference {
            lhs, rhs, index, ..
        } => vec![*lhs, *rhs, *index],
        Ins::LoopValue { rhs } => vec![*rhs],
        Ins::FindVariable {
            owner, index, skip, ..
        } => vec![*owner, *index, *skip],
        Ins::World { operands, .. } => operands.iter().map(|(_, o)| *o).collect(),
        _ => Vec::new(),
    };
    all.into_iter().flatten().collect()
}

/// Every member a path in operand `o` reaches, its other point and its
/// expression's sides included.
fn members_in(
    program: &guac_script::Program,
    o: guac_script::OperandId,
    out: &mut Vec<guac_script::MemberId>,
) {
    use guac_script::{Elem, Operand};
    match program.operands.get(o as usize) {
        Some(Operand::Path { elems, other, .. }) => {
            out.extend(elems.iter().filter_map(|e| match e {
                Elem::Member(m) => Some(*m),
                _ => None,
            }));
            if let Some(x) = other {
                members_in(program, *x, out);
            }
        }
        Some(Operand::Expr { a, b, .. }) => {
            for x in [a, b].into_iter().flatten() {
                members_in(program, *x, out);
            }
        }
        None => {}
    }
}

/// openspec AS.364: every member the card game's three streams' scripts
/// name, linked beside hub stage 2 with the interface's model on as the
/// TV's run has it, is the VM's own (a builtin or a packed value's part the
/// VM computes) or registered: `viewportinfo.alternate viewport` among the
/// registered, and since openspec AS.1840 the Wii U instruction page's pair
/// (`wiicontroller.button 1`, `scriptcontroller.wii`, never down on the
/// PS3), which level 209's war machine reads too.
#[test]
#[ignore = "reads the Giants dump"]
fn the_card_streams_name_no_member_the_tv_lacks() {
    use guac_script::MemberId;
    let (run, _found) = run_on_level(Mode::Play, STAGES[1].0, setup(&[]));
    let program = run.vm.program_arc();
    let members = run.vm.config().members.clone();
    let units: Vec<u16> = run
        .world
        .card_streams
        .units
        .iter()
        .filter(|(a, _)| guacamole::card_game::STREAMS.contains(a))
        .map(|(_, u)| *u)
        .collect();
    assert_eq!(units.len(), 3, "{:?}", run.world.card_streams.units);
    let vm_own: Vec<MemberId> = guac_script::members::INIT_CHAIN
        .iter()
        .filter(|r| r.keeper == guac_script::members::Keeper::Vm)
        .map(|r| MemberId::named(r.namespace, r.name))
        .collect();
    let (mut ops, mut seen) = (0, std::collections::BTreeSet::new());
    for s in program.scripts.iter().filter(|s| units.contains(&s.unit)) {
        for &op in &s.ops {
            ops += 1;
            for o in operands_of(&program.ops[op as usize]) {
                let mut ms = Vec::new();
                members_in(&program, o, &mut ms);
                seen.extend(ms);
            }
        }
    }
    let lacking: Vec<String> = seen
        .iter()
        .filter(|&&m| {
            guac_script::Builtin::of(m).is_none()
                && members.get(m).is_none()
                && !vm_own.contains(&m)
        })
        .map(|&m| members.name(m))
        .collect();
    println!("{ops} ops, {} members, lacking {lacking:?}", seen.len());
    let alternate = MemberId::named("viewportinfo", "alternate viewport");
    assert!(seen.contains(&alternate) && members.get(alternate).is_some());
    let wii = [
        MemberId::named("wiicontroller", "button 1"),
        MemberId::named("scriptcontroller", "wii"),
    ];
    let mut lacking_ids: Vec<MemberId> = seen
        .iter()
        .copied()
        .filter(|&m| {
            guac_script::Builtin::of(m).is_none()
                && members.get(m).is_none()
                && !vm_own.contains(&m)
        })
        .collect();
    lacking_ids.sort();
    assert!(lacking_ids.is_empty(), "{lacking:?}");
    for m in wii {
        assert!(
            seen.contains(&m) && members.get(m).is_some(),
            "{}",
            members.name(m)
        );
    }
}

/// What a played game on hub stage 2 came to ([`dreadbeards_games`]): each
/// game's end (the step, the manager's last behaviour and the pirate's next
/// one), the opponent's rolls, the behaviours' stays, every stop, the card
/// streams still running after, and the leftovers before the yes and after
/// the run's last game.
#[derive(Debug)]
struct Played {
    games: Vec<Game>,
    /// The VM's sliders running as each game ended (openspec AS.920).
    sliders: Vec<usize>,
    /// The live clones of the card game's misc streams' templates (a stone's
    /// asset, the hand select) as each game ended (openspec AS.880).
    misc_clones: Vec<usize>,
    picks: cards::Picks,
    stays: cards::Stays,
    stops: Vec<guac_script::Halt>,
    running: Vec<String>,
    before: std::collections::BTreeMap<String, String>,
    after: std::collections::BTreeMap<String, String>,
    pirate: Option<String>,
    steps: u32,
    /// His spawn sequence over after the run ([`cards::free`]).
    free: bool,
    /// The farthest a full stick walked him, of eight headings
    /// ([`cards::walk_off`]).
    moved: f32,
    streams: Vec<Option<String>>,
    /// How many times the hero was put back after a game ([`cards::hero_back`]).
    backs: u32,
    /// Whether one was while a scene held the players (openspec AS.481:
    /// the original's portal delays a character's entry until it ends).
    held_back: bool,
    /// The board's two chances as his call set them (`best move - 1 %`,
    /// `best move - 2 %`), read off the first game.
    chances: Option<(i32, i32)>,
    /// The music playing (`mu_` beds and the board music), by name, at each
    /// step it changed (openspec AS.2243).
    music: Vec<(u32, Vec<String>)>,
    /// Each card game sound a play started, by its archive's stem and name
    /// (a run given the card game's book, [`card_book`]).
    card_plays: std::collections::BTreeSet<(String, String)>,
    /// Each start of a card game sound the book had nothing playable for,
    /// by name, with why.
    card_misses: std::collections::BTreeSet<(String, String)>,
    /// Each start of one held off by its own limit (its instances on its
    /// actor or everywhere full): found and playable, the original's rule.
    card_limited: std::collections::BTreeSet<(String, String)>,
    /// Each template of a card archive the scripts cloned while a game was
    /// on, by name, with its model's path (openspec AS.531).
    card_clones: std::collections::BTreeMap<String, Option<String>>,
    /// Each zone the run's atmospherics stood in, in order, with what the TV
    /// lights by there ([`guacamole::atmospherics::asked`] then `lit`, the
    /// stage's part and the zones read off the run: openspec AS.2053,
    /// AS.2057), none where it refuses.
    zones: Vec<(i32, Option<guac_ir::level::AtmosphericZone>)>,
    /// The card archives joined to the run, in order.
    joined: Vec<String>,
    /// Each hand select's offer the run answered as the TV does, and the
    /// player's hand at each quit's first pick, by stone (openspec AS.555).
    offers: Vec<guacamole::card_game::HandOffer>,
    hands: Vec<Vec<u16>>,
    /// Each change of what a pirate's loot puts up (openspec AS.673): the
    /// stone given, whether its title and name strings read words, whether
    /// the coins' report is up.
    loots: Vec<(Option<u16>, bool, bool, bool)>,
    /// At each of the score header's updates, the score as the TV reads it
    /// and the board's stones a side (openspec AS.556).
    scores: Vec<ScoreUpdate>,
    /// At each of those updates, the board's stones drawn on the other side
    /// from their owner's (openspec AS.672), with the step.
    frames_off: Vec<(u32, Vec<cards::FrameOff>)>,
}

/// At a score header update: the score as the TV reads it and the board's
/// stones a side, each the player's first (openspec AS.556).
type ScoreUpdate = (Option<(i32, i32)>, Option<(i32, i32)>);

/// One game's end.
#[derive(Debug, Clone, PartialEq)]
struct Game {
    seed: u32,
    started: u32,
    ended: u32,
    board: Option<String>,
    pirate: Option<String>,
    /// His loot's behaviours the game went through, in order (a win's).
    loot: Vec<String>,
}

/// The pirate's behaviours while his loot's reports are up (openspec
/// AS.368): a player presses accept on each.
const LOOT_WAITS: [&str; 3] = [
    "wait for loot to be awarded",
    "wait for 2d sprites to be ready",
    "wait for loot theatrics",
];

/// How a game is played and when it's over ([`dreadbeards_games`]).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Plan {
    /// Played by `policy` to the board's report, accepted: a loss ends in
    /// the replay (the board's next game), a win in his loot.
    Play(cards::Policy),
    /// Quit through the board's own confirm at the player's first pick.
    Quit,
    /// His question answered no: no game, his talk over at his `wait for
    /// player` (the run a game is set beside).
    Decline,
    /// The hand select backed out of as its back button does (openspec
    /// AS.557): no board, his talk over at his `wait for player`.
    BackOut,
    /// The hand select answered with this hand of the player's own as the
    /// TV's hand select answers it (openspec AS.555), then quit at the first
    /// pick.
    Custom([u16; 5]),
}

/// Hub stage 2's intro played, the hero set by Dreadbeard, his talk button
/// pressed until his question and a yes answered as the TV's modal answers
/// it, in a run that plays the card game (`CardStreams::play_games`); each
/// of `plans` a game, seeded from its seed as the board starts it
/// ([`cards::seed`]); a quit game's next is asked for with another yes. The
/// run ends when the last game is over: a loss at the replay's start, a win
/// at his `wait for loot theatrics` (AS.368's), a quit at his `wait for
/// player`; then a full stick for 150 steps (when he's free to walk).
fn dreadbeards_games(plans: &[(Plan, u32)], cap: u32) -> Played {
    dreadbeards_games_with(plans, cap, None)
}

/// [`dreadbeards_games`] with the card game's archives' sounds read by the
/// TV's own load off the extract at `card_extract` ([`card_book`]) beside
/// the run's.
fn dreadbeards_games_with(
    plans: &[(Plan, u32)],
    cap: u32,
    card_extract: Option<&std::path::Path>,
) -> Played {
    let (stage, intro) = STAGES[1];
    let (mut run, _found) = run_on_level(Mode::Play, stage, setup(&[]));
    run.world.card_streams.play_games();
    if LOOT_TO_ACCEPT.get() {
        run.world.card_streams.leave_loot_to_accept();
    }
    let card_stems: std::collections::HashSet<String> = match card_extract {
        Some(dir) => {
            let (book, stems) = card_book(&run, dir).0;
            let ours = run
                .world
                .card_streams
                .units
                .iter()
                .map(|(a, _)| guac_sound::stem(a))
                .collect();
            run.world.set_sounds(book, stems);
            ours
        }
        None => Default::default(),
    };
    let mut music: Vec<(u32, Vec<String>)> = Vec::new();
    let mut card_plays = std::collections::BTreeSet::new();
    let mut card_misses = std::collections::BTreeSet::new();
    let mut card_limited = std::collections::BTreeSet::new();
    let mut card_clones = std::collections::BTreeMap::new();
    let card_units = run.world.card_streams.unit_list();
    let mut stops = Vec::new();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap());
    }
    run.join().unwrap();
    let intro = run.placement(intro);
    while !run.vm.removed(intro) {
        assert!(run.steps < 3600, "the intro's end");
        stops.extend(run.step_play().unwrap());
    }
    for _ in 0..30 {
        stops.extend(run.step_play().unwrap());
    }
    let id = run.placement("Dreadbeard");
    let at = guac_motion::seam::Vec3::from_array(
        run.files
            .placed
            .iter()
            .find(|p| p.obj.unit == LEVEL && p.name == "Dreadbeard")
            .expect("his placement")
            .position,
    ) + guac_motion::seam::Vec3::new(1.5, 0.5, 1.5);
    run.put(at, 0.0);
    for _ in 0..10 {
        stops.extend(run.step_play().unwrap());
    }
    let before = cards::leftovers(&run);
    let (mut picks, mut stays) = (cards::Picks::default(), cards::Stays::default());
    let mut games: Vec<Game> = Vec::new();
    let mut sliders = Vec::new();
    let mut misc_clones = Vec::new();
    let mut player = cards::Player::new(cards::Policy::Naive);
    let (mut read, mut asked, mut quit_sent) = (0, false, false);
    let mut was_board: Option<String> = None;
    let mut last_board: Option<String> = None;
    let start = run.steps;
    let debug = std::env::var_os("AS366_DEBUG").is_some();
    let mut declined: Option<u32> = None;
    let mut backs = 0;
    // Whether he was put back while a scene held the players.
    let mut held_back = false;
    let mut chances = None;
    let mut dbg_pirate: Option<String> = None;
    // The last game's end (or the start): a run with no game over in
    // [`STALL`] steps is a stuck board and ends there.
    let mut last_end = start;
    // A custom hand needs stones collected: the save given the starter
    // stones (a fresh save's first win at Fangs collects them) through the
    // scripts' own `Save - Collection Get/Set - Card`, as a family's save
    // after that win would hold them.
    if plans.iter().any(|(p, _)| matches!(p, Plan::Custom(_))) {
        let given = run
            .with_host(guacamole::card_game::give_starter_stones)
            .unwrap_or_else(|h| panic!("the collection: {h}"));
        assert!(given, "the game systems run");
    }
    // The TV's hand select answers the page where a plan asks it to.
    if plans
        .iter()
        .any(|(p, _)| matches!(p, Plan::BackOut | Plan::Custom(_)))
    {
        run.world.card_streams.answer_hands_on_screen();
    }
    let mut offers = Vec::new();
    let mut loots: Vec<(Option<u16>, bool, bool, bool)> = Vec::new();
    let mut hands = Vec::new();
    let mut scores = Vec::new();
    let mut frames_off = Vec::new();
    let mut zones: Vec<(i32, Option<guac_ir::level::AtmosphericZone>)> = Vec::new();
    let part = atmosphere_part(stage);
    // Each hand select the TV's screen answers is answered once.
    let screen_plans = plans
        .iter()
        .filter(|(p, _)| matches!(p, Plan::BackOut | Plan::Custom(_)))
        .count();
    while run.steps - start < cap && run.steps - last_end < STALL {
        // The game on, else the next one asked for.
        let on = games.iter().position(|g| g.ended == 0);
        let Some(&(plan, _)) = plans.get(on.unwrap_or(games.len())) else {
            break;
        };
        if on.is_none() && !asked {
            let press = cutscene_name(&run).is_none() && run.steps.is_multiple_of(20);
            talk_button(&mut run, press);
        } else if let Plan::BackOut | Plan::Custom(_) = plan
            && offers.len() < screen_plans
            && let Some(offer) = guacamole::card_game::hand_offer(&run.vm)
        {
            offers.push(offer);
            let done = run
                .with_host(|vm, host| match plan {
                    Plan::Custom(hand) => guacamole::card_game::play_hand(
                        vm,
                        host,
                        &guacamole::card_game::HandChoice::Custom(hand.to_vec()),
                    ),
                    _ => guacamole::card_game::back_out_of_hand_select(vm, host),
                })
                .unwrap_or_else(|h| panic!("the hand select's answer: {h}"));
            assert!(done, "the hand select answered");
            if plan == Plan::BackOut {
                games.push(Game {
                    seed: 0,
                    started: run.steps,
                    ended: 0,
                    board: None,
                    pirate: None,
                    loot: Vec::new(),
                });
            }
        } else if let Plan::Play(policy) = plan {
            player.policy = policy;
            let mut pad = player.pad(&run);
            // His loot's reports wait on a player's accept (openspec AS.368):
            // pressed as a player reads each one.
            if cards::manager(&run).is_none()
                && run
                    .vm
                    .behaviour(id)
                    .is_some_and(|b| LOOT_WAITS.contains(&b))
            {
                pad.actions[0] = run.steps % 20 < 2;
            }
            run.bench.pads[0] = pad;
        } else {
            talk_button(&mut run, false);
        }
        stops.extend(run.step_play().unwrap());
        if let Some(l) = guacamole::card_game::loot_up(&run.vm, &run.world) {
            let words = |v: Option<Value>| v.and_then(|v| run.world.text_of(v)).is_some();
            let now = (l.stone, words(l.card_title), words(l.stone_name), l.coins);
            if loots.last() != Some(&now) {
                loots.push(now);
            }
        }
        if let Some(p) = guacamole::prompt::up(&run.vm, &run.world) {
            read += 1;
            if read >= READING {
                read = 0;
                let yes = plan != Plan::Decline;
                let answered = run
                    .with_host(|vm, host| guacamole::prompt::answer(vm, host, &p, yes))
                    .unwrap_or_else(|h| panic!("the answer: {h}"));
                assert!(answered);
                asked = true;
                if !yes {
                    declined = Some(run.steps);
                }
                if debug {
                    println!("AS366 step {} yes", run.steps);
                }
            }
        }
        if debug {
            let b = run.vm.behaviour(id).map(str::to_owned);
            if b != dbg_pirate {
                println!(
                    "AS366 step {} pirate {b:?} board {:?} streams {:?} menu {:?}",
                    run.steps,
                    cards::board(&run),
                    run.world.streams.back(),
                    guacamole::card_game::page_up(&run.vm).map(|p| p.2)
                );
                dbg_pirate = b;
            }
        }
        for p in run.world.plays() {
            if card_stems.contains(&p.id.stem) {
                card_plays.insert((p.id.stem.clone(), p.name.clone().unwrap_or_default()));
            }
        }
        for r in run.world.sounds_refused() {
            if card_stems.contains(&r.id.stem) {
                let line = (r.name.clone().unwrap_or_default(), r.why.clone());
                match r.why.ends_with(" on its actor") || r.why.ends_with(" everywhere") {
                    true => card_limited.insert(line),
                    false => card_misses.insert(line),
                };
            }
        }
        for h in run.world.clones() {
            if run.world.removed(h) {
                continue;
            }
            if let Some(p) = run
                .world
                .actor(h)
                .and_then(|a| a.template)
                .and_then(|t| run.world.template(t))
                .filter(|p| card_units.contains(&p.obj.unit))
            {
                card_clones
                    .entry(p.name.clone())
                    .or_insert_with(|| p.model.clone());
            }
        }
        // What the TV lights by: the run's ask and the zones it reads off the
        // run beside the stage's part, as `level::read_zone` hands them to
        // `follow_zone` (openspec AS.2057).
        // The last read while a zone holds, so a switch's blend has run out.
        if let (Some(now), extra) = guacamole::atmospherics::asked(&run.vm, Some(&part)) {
            let lit = guacamole::atmospherics::lit(&part, &extra, &now).ok();
            match zones.last_mut() {
                Some((id, last)) if *id == now.to => *last = lit,
                _ => zones.push((now.to, lit)),
            }
        }
        picks.note(&run);
        stays.note(&run);
        if chances.is_none() {
            chances = cards::chances(&run);
        }
        if cards::hero_back(&mut run) {
            backs += 1;
            held_back |= guacamole::anchors::scene_holds(&run.vm);
        }
        let now = cards::board(&run);
        // The score header's numbers against the board's own stones, at each
        // of the header's updates (openspec AS.556).
        if now.as_deref() == Some("delay after updating score header")
            && was_board.as_deref() != now.as_deref()
        {
            scores.push((
                guacamole::card_game::score(&run.vm, &run.world),
                cards::on_board(&run),
            ));
            frames_off.push((run.steps, cards::frames_off_owner(&run)));
        }
        let pirate = run.vm.behaviour(id).map(str::to_owned);
        if let Some(g) = games.last_mut().filter(|g| g.ended == 0)
            && let Some(b) = pirate.as_deref()
            && LOOT_WAITS.contains(&b)
            && !g.loot.iter().any(|l| l == b)
        {
            g.loot.push(b.to_owned());
        }
        // The game on over: a quit at his wait for the player, a win at his
        // loot's wait, a loss at the replay's start.
        if let Some(i) = on {
            let over = match plan {
                Plan::Quit | Plan::Decline | Plan::BackOut | Plan::Custom(_) => {
                    pirate.as_deref() == Some("wait for player")
                }
                Plan::Play(_) => {
                    pirate.as_deref() == Some("wait for player")
                        || (was_board.as_deref() == Some(cards::LOST)
                            && now.as_deref() == Some(cards::GAME_START))
                }
            };
            if over {
                sliders.push(run.vm.sliders_running());
                misc_clones.push(misc_clones_live(&run));
                let g = &mut games[i];
                g.ended = run.steps;
                last_end = run.steps;
                g.board = last_board.clone();
                g.pirate = pirate.clone();
                // A quit's next game is asked for again, the hero set by
                // him again as a talk sets him; a loss's replay starts on
                // its own.
                asked = !matches!(plan, Plan::Quit | Plan::BackOut | Plan::Custom(_));
                if !asked {
                    run.put(at, 0.0);
                }
            }
        }
        // A declined question: a "game" of no board from the answer to his
        // talk's end.
        if on.is_none()
            && plan == Plan::Decline
            && let Some(at) = declined
            && pirate.as_deref() == Some("wait for player")
        {
            games.push(Game {
                seed: 0,
                started: at,
                ended: run.steps,
                board: None,
                pirate: pirate.clone(),
                loot: Vec::new(),
            });
            declined = None;
        }
        // A game's start, seeded: the first, each replay and each asked again.
        if now.as_deref() == Some(cards::GAME_START)
            && was_board.as_deref() != now.as_deref()
            && let Some(&(_, seed)) = plans.get(games.len())
        {
            cards::seed(&mut run, seed);
            games.push(Game {
                seed,
                started: run.steps,
                ended: 0,
                board: None,
                pirate: None,
                loot: Vec::new(),
            });
            quit_sent = false;
        }
        if games.last().is_some_and(|g| g.ended == 0)
            && matches!(plans[games.len() - 1].0, Plan::Quit | Plan::Custom(_))
            && now.as_deref() == Some(cards::PICK_STONE)
            && !quit_sent
        {
            assert!(
                run.world.card_streams.board_up(),
                "the board reads up at its pick, step {}",
                run.steps
            );
            hands.push(cards::hand(&run));
            quit_sent = run
                .with_host(guacamole::card_game::quit)
                .unwrap_or_else(|h| panic!("the quit: {h}"));
            // openspec AS.876: the quit removes the board's controller there
            // and then, and the board reads down at once, so the TV's camera
            // that frame knows its place is empty; it stood until the quit.
            if quit_sent {
                assert!(
                    !run.world.card_streams.board_up(),
                    "the board read down as the quit takes it, step {}",
                    run.steps
                );
            }
        }
        // openspec AS.876: read again after the step as the TV reads it, the
        // board stands only while its manager does (a game's end takes the
        // manager, the stones with it, a step before the controller).
        guacamole::card_game::note_board(&run.vm, &mut run.world);
        let playing = music_playing(&run);
        if music.last().is_none_or(|(_, m)| *m != playing) {
            music.push((run.steps, playing));
        }
        if guacamole::card_game::manager(&run.vm, &run.world).is_none() {
            assert!(
                !run.world.card_streams.board_up(),
                "no manager, the board reads down, step {}",
                run.steps
            );
        }
        if now.is_some() {
            last_board.clone_from(&now);
        }
        was_board = now;
        if games.len() == plans.len() && games.iter().all(|g| g.ended > 0) {
            break;
        }
    }
    talk_button(&mut run, false);
    // His character back once no scene holds him ([`cards::hero_back`]).
    for _ in 0..1200 {
        if !run.minion.is_some_and(|m| run.vm.removed(m)) {
            break;
        }
        stops.extend(run.step_play().unwrap());
        if cards::hero_back(&mut run) {
            backs += 1;
            held_back |= guacamole::anchors::scene_holds(&run.vm);
        }
    }
    let after = cards::leftovers(&run);
    if debug {
        let m = run.minion;
        println!(
            "AS366 after: backs {backs}, minion {m:?} removed {:?} asleep {:?} behaviour {:?} stopped {:?}, hero handle {} actor active {:?}, cutscene {:?}, held {:?} suspended {:?} in order {:?}",
            m.map(|m| run.vm.removed(m)),
            m.map(|m| run.vm.asleep(m)),
            m.and_then(|m| run.vm.behaviour(m)),
            m.and_then(|m| run.vm.stopped(m).map(ToString::to_string)),
            run.hero,
            run.world.actor(run.hero).map(|a| (a.removed, a.range)),
            cutscene_name(&run),
            m.map(|m| run.vm.is_held(m)),
            m.map(|m| run.vm.is_suspended(m)),
            m.and_then(|m| run.vm.handle_of(m)).map(|h| {
                let name = run.world.name(h);
                run.vm
                    .tick_order()
                    .iter()
                    .filter(|(_, n)| *n == name)
                    .count()
            })
        );
        if let Some(m) = run.minion {
            let mut last = None;
            for k in 0..20 {
                stops.extend(run.step_play().unwrap());
                let now = (
                    run.vm.active_seconds(m),
                    run.vm.behaviour(m).map(str::to_owned),
                    run.vm.resting(m),
                    run.vm.is_activator(m),
                );
                if last.as_ref() != Some(&now) {
                    println!(
                        "AS366 after +{k}: minion active {:?} behaviour {:?} resting {} activator {}",
                        now.0, now.1, now.2, now.3
                    );
                    last = Some(now);
                }
            }
            if let Some(d) = run.vm.local(m, "description").map(|v| run.vm.value(v)) {
                println!(
                    "AS366 description {d:?}: {:?}",
                    run.vm
                        .fields(d)
                        .iter()
                        .filter(|(n, _)| n.contains("state")
                            || n.contains("disable")
                            || n.contains("lock"))
                        .map(|(n, v)| format!("{n}={v:?}"))
                        .collect::<Vec<_>>()
                );
            }
            let hero = run.hero;
            println!(
                "AS366 hero bench {:?}, world actor {:?}",
                run.bench.heroes.contains_key(&hero),
                run.world.actor(hero).map(|a| (a.position, a.removed))
            );
        }
    }
    let pirate = run.vm.behaviour(id).map(str::to_owned);
    let running = cards::streams_running(&run);
    // Free to walk, where the game's over and his scene let him go: his
    // spawn sequence over (openspec AS.481), a full stick on each of eight
    // headings, 150 steps each.
    let free = cards::free(&mut run, 300, &mut stops);
    let walks = cards::walk_off(&mut run, 150, &mut stops);
    let moved = walks.iter().copied().fold(0.0, f32::max);
    println!(
        "Dreadbeard's games: {games:?}; rolls: first landed {} of {} ({:.1}%), second {:.1}% of {}; longest unpressed stay {:?}; {} stops; running after {running:?}; free {free}, walked {walks:.1?}; steps {}",
        picks.first_landed,
        picks.attempts,
        picks.first(),
        picks.second(),
        picks.count(),
        stays.longest_unpressed(),
        stops.len(),
        run.steps
    );
    Played {
        music,
        games,
        sliders,
        misc_clones,
        picks,
        stays,
        stops,
        running,
        before,
        after,
        pirate,
        steps: run.steps,
        free,
        moved,
        streams: run.world.streams.iter().cloned().collect(),
        backs,
        held_back,
        chances,
        card_plays,
        card_misses,
        card_limited,
        card_clones,
        zones,
        joined: run
            .world
            .card_streams
            .joined
            .iter()
            .map(|(a, _)| (*a).to_owned())
            .collect(),
        offers,
        hands,
        scores,
        frames_off,
        loots,
    }
}

/// openspec AS.560: the card board's cursor steps are file literals (`Get
/// Desired Move`'s `move direction`, 0x0000_FFF0 as one arc of the stick's
/// heading hands it over), x their low half, so the test player's square reads
/// that one a column, not a row: read the other way round, its stick walks
/// the wrong axis and a strong player sees three squares, not eight.
#[test]
fn a_cursor_step_off_the_disc_is_a_column() {
    let step = guac_script::Literal {
        class: guac_script::LiteralClass::Screen,
        bits: 0x0000_FFF0,
        random: false,
    };
    assert_eq!(cards::square(step.value()), Some((-1, 0)));
    assert_eq!(
        cards::square(Value::Screen(guacamole::viewport::pack_screen(2.0, 1.0))),
        Some((2, 1))
    );
}

/// The steps a played run may go without a game over before it's called
/// stuck and ends (a game is about 3,900): a broken board fails its test
/// in minutes rather than at the run's cap.
const STALL: u32 = 20_000;

/// The seeds of [`dreadbeards_game_quit_lost_and_won_each_end_in_his_own_next_behaviour`]'s
/// three games: the quit's, the naive player's loss and the strong
/// player's win (each found by playing; a seed's game is the same to the
/// step from the same start). The win's seed was 4 until the runs held the
/// board's strings as the TV does (openspec AS.913): a UI animation timed by
/// its text then starts the board 10 steps later, the level's own draws (the
/// music controller's rolls) land elsewhere in the game off the one
/// generator, and seed 4's strong game is lost; seed 3's is won.
const DREADBEARDS_SEEDS: [u32; 3] = [1, 2, 3];

/// openspec AS.366: Dreadbeard's card game played on the VM, headless, on
/// hub stage 2 (3 by 3, his call's chances), three games in one run: quit
/// at the first pick through the board's own confirm, which ends in his
/// quit scene and `wait for player`; asked again and lost by a naive player,
/// whose report's accept ends in the replay (the board's next game); that
/// replay won by a strong player, which ends in his loot's `wait for loot
/// theatrics` (AS.368's). The hand the hand select's own recommended-hand
/// macro chose, the cursor and accept by pad 0, the flips, the opponent and
/// the end the scripts'. Nothing stops, no card stream's placement but a
/// stone's runs after, and he walks once the game's over.
#[test]
#[ignore = "reads the Giants dump"]
fn dreadbeards_game_quit_lost_and_won_each_end_in_his_own_next_behaviour() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let seeds: Vec<u32> = std::env::var("AS366_SEEDS").map_or(DREADBEARDS_SEEDS.to_vec(), |v| {
        v.split(',').map(|s| s.parse().unwrap()).collect()
    });
    let played = dreadbeards_games(
        &[
            (Plan::Quit, seeds[0]),
            (Plan::Play(cards::Policy::Naive), seeds[1]),
            (Plan::Play(cards::Policy::Strong), seeds[2]),
        ],
        40_000,
    );
    for g in &played.games {
        println!("game {g:?}, {} steps", g.ended - g.started);
    }
    for d in cards::differ(&played.before, &played.after) {
        println!("left: {d}");
    }
    println!(
        "streams asked: {:?}; put back {}",
        played.streams, played.backs
    );
    assert_eq!(played.games.len(), 3, "{:?}", played.games);
    let [quit, lost, won] = [&played.games[0], &played.games[1], &played.games[2]];
    assert_eq!(quit.pirate.as_deref(), Some("wait for player"), "{quit:?}");
    assert_eq!(lost.board.as_deref(), Some(cards::LOST), "{lost:?}");
    assert_eq!(won.board.as_deref(), Some(cards::WON), "{won:?}");
    // His loot's reports passed on the player's accept (openspec AS.368):
    // the win runs through his loot to his own win scene and back to his
    // wait for the player, his script's own way, no stand-in.
    // (`wait for loot to be awarded` passes inside its first step here.)
    assert_eq!(won.loot, LOOT_WAITS[1..], "{won:?}");
    assert_eq!(won.pirate.as_deref(), Some("wait for player"), "{won:?}");
    assert_eq!(played.pirate.as_deref(), Some("wait for player"));
    assert!(played.stops.is_empty(), "{:#?}", played.stops);
    // The board, the hand select and the reward card's sprites down.
    assert!(played.running.is_empty(), "{:?}", played.running);
    // The score header's numbers are the board's stones a side at every
    // update (openspec AS.556).
    println!("score updates: {}", played.scores.len());
    assert!(played.scores.len() >= 10, "{:?}", played.scores);
    for (read, board) in &played.scores {
        assert!(read.is_some() && read == board, "{:?}", played.scores);
    }
    // And every stone's frame on its owner's side at each of them: its
    // stock held at its last turn, not back at its idle (openspec AS.672).
    let off: Vec<_> = played
        .frames_off
        .iter()
        .filter(|(_, o)| !o.is_empty())
        .collect();
    assert!(off.is_empty(), "frames off their owner: {off:?}");
    assert_eq!(
        played.backs, 2,
        "the hero put back after the quit and the win"
    );
    // After the win's scene he walks (openspec AS.481's hold ends with his
    // loot's wait).
    assert!(played.free, "free after his win");
    assert!(!played.held_back, "put back under a scene");
    assert!(played.moved > 3.0, "walked {:.1}", played.moved);
    // No behaviour of the board's, the player's own waits aside, outstays
    // the game's own longest (the stone's 3D presentation and the flips).
    let (longest, stay) = played.stays.longest_unpressed().expect("a stay");
    println!(
        "longest unpressed stay: {longest} {stay} steps; all {:?}",
        played.stays.longest
    );
    assert!(stay <= STAY_CAP, "{longest}: {stay} steps");
    println!(
        "{:.1} s, {} steps, load at end: {}",
        started.elapsed().as_secs_f64(),
        played.steps,
        load()
    );
}

thread_local! {
    /// This test thread's games leave the pirate's loot to the scripts' own
    /// accept (openspec AS.670), the TV's pass off.
    static LOOT_TO_ACCEPT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// openspec AS.670: Dreadbeard's won game's loot passes on the player's own
/// presses with the TV's pass (`card-loot-accept`) off: the bottom face is
/// the scripts' `accept button` while the pad's actions reach the run, so
/// both reports pass and his win runs on to `wait for player`. (On the TV the
/// hero isn't joined during his loot, so there the pass still stands.)
#[test]
#[ignore = "reads the Giants dump"]
fn dreadbeards_loot_passes_on_the_scripts_own_accept() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    LOOT_TO_ACCEPT.set(true);
    let played = dreadbeards_games(
        &[
            (Plan::Quit, DREADBEARDS_SEEDS[0]),
            (Plan::Play(cards::Policy::Naive), DREADBEARDS_SEEDS[1]),
            (Plan::Play(cards::Policy::Strong), DREADBEARDS_SEEDS[2]),
        ],
        40_000,
    );
    assert_eq!(played.games.len(), 3, "{:?}", played.games);
    let won = &played.games[2];
    println!("game {won:?}");
    assert_eq!(won.board.as_deref(), Some(cards::WON), "{won:?}");
    assert_eq!(won.loot, LOOT_WAITS[1..], "{won:?}");
    assert_eq!(won.pirate.as_deref(), Some("wait for player"), "{won:?}");
    assert!(played.stops.is_empty(), "{:#?}", played.stops);
    // What the TV draws of it (openspec AS.673): the stone given and its
    // title's and name's words. (No coins' report of its own comes up in
    // Dreadbeard's win here.)
    println!("the loot as read: {:?}", played.loots);
    assert!(
        played
            .loots
            .iter()
            .any(|(stone, title, name, _)| stone.is_some() && *title && *name),
        "{:?}",
        played.loots
    );
    println!(
        "{:.1} s, {} steps, load at end: {}",
        started.elapsed().as_secs_f64(),
        played.steps,
        load()
    );
}

/// openspec AS.557: backed out of at the hand select (its own back button's
/// action, as the TV's hand select runs it), the game ends before a board:
/// Dreadbeard back at his `wait for player`, no board joined, his talk his
/// again, nothing stopped.
#[test]
#[ignore = "reads the Giants dump"]
fn a_back_out_at_the_hand_select_ends_in_his_wait_for_player() {
    println!("load at start: {}", load());
    let played = dreadbeards_games(&[(Plan::BackOut, 0)], 20_000);
    println!("games {:?}, offers {:?}", played.games, played.offers);
    assert_eq!(played.offers.len(), 1, "{:?}", played.offers);
    assert_eq!(played.games.len(), 1, "{:?}", played.games);
    assert_eq!(played.games[0].pirate.as_deref(), Some("wait for player"));
    assert!(played.games[0].ended > 0, "{:?}", played.games);
    assert!(
        !played
            .joined
            .iter()
            .any(|j| j == guacamole::card_game::BOARD),
        "no board: {:?}",
        played.joined
    );
    assert!(played.stops.is_empty(), "{:#?}", played.stops);
    assert!(played.running.is_empty(), "{:?}", played.running);
    assert!(played.free, "free after the back-out");
    println!("load at end: {}", load());
}

/// openspec AS.555: a save holding six stones offers them, and a hand of
/// the player's own (one slot changed off the recommended) played as the
/// TV's hand select plays it is the hand the board deals him.
#[test]
#[ignore = "reads the Giants dump"]
fn a_custom_hand_is_the_hand_the_board_deals() {
    println!("load at start: {}", load());
    let mine = [53, 12, 15, 29, 46];
    let played = dreadbeards_games(&[(Plan::Custom(mine), 1)], 20_000);
    println!(
        "games {:?}, offers {:?}, hands {:?}",
        played.games, played.offers, played.hands
    );
    assert_eq!(played.offers.len(), 1, "{:?}", played.offers);
    assert_eq!(
        played.offers[0].collection,
        guacamole::card_game::STARTER_STONES
    );
    assert!(
        guacamole::card_game::hand_takes(
            &played.offers[0].recommended,
            &guacamole::card_game::STARTER_STONES
        ),
        "recommended off the collection: {:?}",
        played.offers[0]
    );
    assert_ne!(played.offers[0].recommended, mine, "a changed hand");
    let mut dealt = played.hands.first().cloned().expect("a hand dealt");
    dealt.sort_unstable();
    let mut want = mine.to_vec();
    want.sort_unstable();
    assert_eq!(dealt, want, "the board deals the hand played");
    assert_eq!(played.games[0].pirate.as_deref(), Some("wait for player"));
    assert!(played.stops.is_empty(), "{:#?}", played.stops);
    println!("load at end: {}", load());
}

/// The longest any board behaviour but the player's own waits may last
/// (openspec AS.366): no recording of a card game exists to bound it by, so
/// the bound is the game's own, its slowest stay seen over the 1,000 seeded
/// games ([`dreadbeards_rolls_over_a_thousand_seeded_games`]).
const STAY_CAP: u32 = 600;

/// openspec AS.366: a game is seeded by the run's draws restarted from its
/// seed as the board starts it ([`cards::seed`]), so the same seed from the
/// same start replays it to the step: two runs of hub stage 2, each a naive
/// player's game from seed 7, the board's every behaviour at the same step
/// and the opponent's every pick the same; and a second game after a quit,
/// seeded 7 too, plays the same course as the first, step for step from its
/// own start until the opponent's second pick (the session's generator is
/// the level's scripts' too), the same behaviours and the same end.
#[test]
#[ignore = "reads the Giants dump"]
fn a_seeded_game_replays_to_the_step_and_a_second_plays_the_same() {
    println!("load at start: {}", load());
    let naive = Plan::Play(cards::Policy::Naive);
    let a = dreadbeards_games(&[(naive, 7)], 20_000);
    let b = dreadbeards_games(&[(naive, 7)], 20_000);
    assert_eq!(a.games, b.games);
    assert_eq!(a.stays.order, b.stays.order);
    assert_eq!(a.picks.trace, b.picks.trace);
    assert!(!a.picks.trace.is_empty());
    let second = dreadbeards_games(&[(Plan::Quit, 1), (naive, 7)], 20_000);
    assert_eq!(second.games.len(), 2, "{:?}", second.games);
    let (first, again) = (&a.games[0], &second.games[1]);
    assert_eq!(first.board, again.board);
    let relative = |p: &Played, g: &Game| -> Vec<(u32, String)> {
        p.stays
            .order
            .iter()
            .filter(|(at, _)| *at >= g.started && *at <= g.ended)
            .map(|(at, b)| (at - g.started, b.clone()))
            .collect()
    };
    // The same to the step until the opponent's second pick: from there
    // his draws come off the session's generator, which the level's own
    // scripts draw from too, and a level a game's length on draws
    // differently between the board's steps.
    let (r1, r2) = (relative(&a, first), relative(&second, again));
    let second_pick = |r: &[(u32, String)]| {
        r.iter()
            .enumerate()
            .filter(|(_, (_, b))| b == cards::OPPONENT_PICK)
            .nth(1)
            .map(|(i, _)| i + 1)
            .expect("a second pick")
    };
    let upto = second_pick(&r1);
    assert_eq!(upto, second_pick(&r2));
    assert_eq!(r1[..upto], r2[..upto]);
    let visited = |r: &[(u32, String)]| {
        r.iter()
            .map(|(_, b)| b.clone())
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(visited(&r1), visited(&r2), "the same course");
    for p in [&a, &b, &second] {
        assert!(p.stops.is_empty(), "{:#?}", p.stops);
    }
    println!(
        "seed 7: {:?}, {} picks, {} steps; again after a quit from step {}",
        first.board,
        a.picks.trace.len(),
        first.ended - first.started,
        again.started
    );
    println!("load at end: {}", load());
}

/// openspec AS.366: the opponent's rolls over seeded games on hub stage 2
/// (from seed 1000, a weak player's games, each loss's replay the next, a
/// run started again after a win), his call on this stage's 70 and 70
/// ([`cards::Picks`]: the first roll's landings of its draws, the second's
/// of the full lists' picks), no board behaviour but the player's own waits
/// past [`STAY_CAP`], nothing stopped. By default the gate's short run:
/// [`SHORT_GAMES`] games, each roll's share within [`SHORT_POINTS`] of the
/// call's chance (seeded, so the same every run: 325 of 475 first rolls,
/// 68.4%, and 84 of 120 second, 70.0%, the full lists' picks played 0, 84
/// and 36; 83 s alone at load 2.4 to 2.8, openspec AS.480). The
/// box's 1,000 games, within 5 points, only when `AS366_GAMES=1000` asks
/// (about an hour a third: run as three processes by `AS366_FROM` and
/// `AS366_GAMES`, their counts summed; 300 games or more are held to 5
/// points).
#[test]
#[ignore = "reads the Giants dump; 30 games, 1,000 by AS366_GAMES"]
fn dreadbeards_rolls_over_a_thousand_seeded_games() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    // A share of the seeds by `AS366_FROM` and `AS366_GAMES` (the 1,000 run
    // as three processes side by side, their counts summed); the short run
    // by default.
    let from: u32 = std::env::var("AS366_FROM").map_or(0, |v| v.parse().unwrap());
    let games: u32 = std::env::var("AS366_GAMES").map_or(SHORT_GAMES, |v| v.parse().unwrap());
    // Each third of the 1,000 met 5 points alone; a short run gets more.
    let points = if games >= 300 { 5.0 } else { SHORT_POINTS };
    let naive = Plan::Play(cards::Policy::Weak);
    let mut picks = cards::Picks::default();
    let mut longest: std::collections::BTreeMap<String, u32> = Default::default();
    let (mut played, mut runs, mut won, mut steps) = (from, 0, 0, 0u64);
    let games = from + games;
    let mut stops = Vec::new();
    let mut chances = None;
    while played < games {
        let plans: Vec<(Plan, u32)> = (played..games).map(|i| (naive, 1000 + i)).collect();
        // A board stuck mid-game ends its run (a game is about 3,900 steps)
        // and fails on the run with no game over, where an uncapped run
        // would hold the gate for good.
        let cap = GAME_STEPS.saturating_mul(plans.len() as u32);
        let p = dreadbeards_games(&plans, cap);
        runs += 1;
        steps += u64::from(p.steps);
        let done = p.games.iter().filter(|g| g.ended > 0).count() as u32;
        assert!(done > 0, "a run with no game over: {:?}", p.games);
        won += p
            .games
            .iter()
            .filter(|g| g.board.as_deref() == Some(cards::WON))
            .count() as u32;
        played += done;
        picks.attempts += p.picks.attempts;
        picks.first_landed += p.picks.first_landed;
        picks.first += p.picks.first;
        picks.second += p.picks.second;
        picks.last += p.picks.last;
        for (b, n) in &p.stays.longest {
            let e = longest.entry(b.clone()).or_default();
            *e = (*e).max(*n);
        }
        stops.extend(p.stops);
        chances = chances.or(p.chances);
        println!(
            "after {played} games ({runs} runs, {won} won): first {:.1}% of {}, second {:.1}% of {}; {:.0} s, load {}",
            picks.first(),
            picks.attempts,
            picks.second(),
            picks.count(),
            started.elapsed().as_secs_f64(),
            load()
        );
    }
    println!(
        "seeds {} to {}: first landed {} of {}, second {} of {} (last {}); his call's chances: {chances:?}; stays {longest:?}",
        1000 + from,
        999 + games,
        picks.first_landed,
        picks.attempts,
        picks.second,
        picks.count(),
        picks.last
    );
    let (best, second) = chances.expect("his call's chances");
    assert!(picks.attempts > 0 && picks.count() > 0, "{picks:?}");
    assert!(
        (picks.first() - f64::from(best)).abs() <= points,
        "first roll {:.1}% against {best}",
        picks.first()
    );
    assert!(
        (picks.second() - f64::from(second)).abs() <= points,
        "second roll {:.1}% against {second}",
        picks.second()
    );
    // The picks played (openspec AS.480): the first never (its roll writes
    // the first move's stone, refused, guac-script's crate docs), the second
    // at the second roll's chance, the last the rest.
    let shares = picks.played();
    println!(
        "played over {} full lists: first {} ({:.1}%), second {} ({:.1}%), last {} ({:.1}%)",
        picks.first + picks.second + picks.last,
        picks.first,
        shares[0],
        picks.second,
        shares[1],
        picks.last,
        shares[2]
    );
    let reading = [0.0, f64::from(second), 100.0 - f64::from(second)];
    for (k, (got, want)) in shares.iter().zip(reading).enumerate() {
        assert!(
            (got - want).abs() <= points,
            "pick {k}: {got:.1}% against the reading's {want}"
        );
    }
    let worst = longest
        .iter()
        .filter(|(b, _)| !b.starts_with("player turn") && !b.contains("tutorial"))
        .max_by_key(|(_, n)| **n);
    println!("longest unpressed stay over the games: {worst:?}");
    assert!(worst.is_some_and(|(_, n)| *n <= STAY_CAP), "{worst:?}");
    assert!(stops.is_empty(), "{:#?}", &stops[..stops.len().min(10)]);
    println!(
        "{} games in {runs} runs, {steps} steps, {:.0} s, load at end: {}",
        played - from,
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// The steps a run of the rolls' test may take a game, about five
/// times a game's own.
const GAME_STEPS: u32 = 20_000;

/// The gate's short run of [`dreadbeards_rolls_over_a_thousand_seeded_games`]:
/// its games, and how far each roll's share may sit from the call's chance
/// over so few (30 games give 444 first rolls and 120 second).
const SHORT_GAMES: u32 = 30;
const SHORT_POINTS: f64 = 10.0;

/// [`cards::leftovers`] of a run's end with the placements' run numbers off
/// their names and what runs on its own clock (timers, the camera's shake)
/// left out: what two runs settled at the same place should agree on.
fn settled(
    left: &std::collections::BTreeMap<String, String>,
) -> std::collections::BTreeMap<String, String> {
    left.iter()
        .filter(|(k, _)| !k.contains("timer") && !k.contains("shake"))
        .map(|(k, v)| (k.split(" #").next().unwrap_or(k).to_owned(), v.clone()))
        .collect()
}

/// openspec AS.366: what a game leaves behind. Dreadbeard's game quit at
/// its first pick, beside a run whose player answers his question no: each
/// over at his `wait for player`, the scripts' own state of the game
/// systems, the level, the portal, the music and the camera and every
/// running placement by its behaviour the same in both (the board's
/// teardown gave back what its set-up took: the minigame data, the pause
/// menu, the creatures' and the portal's locks, the atmospheric zone, the
/// music, the camera), the hero's own marks aside, no card stream's
/// placement running; after the no a full stick walks him off.
#[test]
#[ignore = "reads the Giants dump"]
fn a_quit_game_leaves_the_hub_as_a_declined_question_does() {
    println!("load at start: {}", load());
    let quit = dreadbeards_games(&[(Plan::Quit, 1)], 20_000);
    let no = dreadbeards_games(&[(Plan::Decline, 0)], 20_000);
    assert_eq!(quit.games.len(), 1, "{:?}", quit.games);
    assert_eq!(no.games.len(), 1, "{:?}", no.games);
    let diff = cards::differ(&settled(&no.after), &settled(&quit.after));
    for d in &diff {
        println!("beside a declined one: {d}");
    }
    for d in cards::differ(&settled(&quit.before), &settled(&quit.after)) {
        println!("before the yes and after the game: {d}");
    }
    assert!(quit.running.is_empty(), "{:?}", quit.running);
    // Put back after the game (openspec AS.481), his minion runs a join's
    // spawn sequence, under designer control until its clip ends, then
    // walks off as after a no: over 3 units in 150 steps.
    println!(
        "walked: {:.1} after the game, {:.1} after a no",
        quit.moved, no.moved
    );
    assert!(quit.free && no.free);
    assert!(!quit.held_back, "put back under the quit's scene");
    assert!(quit.moved > 3.0, "walked {:.1} after the game", quit.moved);
    assert!(no.moved > 3.0);
    // What differs is the hero's own: put back after the game, he's a new
    // entity the camera follows (its target and the def it picked where he
    // stands), his minion's behaviour, and the portal's restore of his
    // stream left its own marks (the reloaded object, the flag no script
    // reads); and the game's quit scene's camera shot.
    let his: [&str; 7] = [
        "camera control data.cam def index",
        "camera control data.trans plane target actor",
        "portal control data.loaded object just changed",
        "portal control data.restore character stream state",
        "placement 009_Eruptor",
        "cs control data.cam shot id counter",
        "cs control data.last cam shot def",
    ];
    let other: Vec<&String> = diff
        .iter()
        .filter(|d| !his.iter().any(|k| d.starts_with(k)))
        .collect();
    assert!(other.is_empty(), "{other:#?}");
    assert!(quit.stops.is_empty() && no.stops.is_empty());
    println!("load at end: {}", load());
}

/// The card game's book for `run` (openspec AS.365): the run's own files
/// beside the card archives' as the TV's level load reads them
/// (`guacamole::sounds::load`) off the extract at `dir`, each card unit by
/// its file there (`scripts/<stem>.igz`); and every sound the dump's card
/// archives hold, read by guac-extract's own reader, looked up on that book
/// by its stem and object: how many play, and each that doesn't by name,
/// with why.
type Book = (
    std::sync::Arc<guac_sound::SoundBook>,
    std::collections::HashMap<u16, String>,
);
fn card_book(run: &Run, dir: &std::path::Path) -> (Book, usize, Vec<(String, String)>) {
    let cards = &run.world.card_streams.units;
    let len = cards
        .iter()
        .map(|(_, u)| *u as usize + 1)
        .max()
        .unwrap_or(0);
    let mut units = vec![String::new(); len];
    for (a, u) in cards {
        units[*u as usize] = guac_extract::scripts::script_path(a);
    }
    let part = guacamole::sounds::load(dir, guac_extract::intros::IrFormat::Postcard, &units);
    let mut parts: Vec<guac_ir::sound::Sounds> = Vec::new();
    let mut stems = std::collections::HashMap::new();
    if let Some(book) = run.world.sound_book() {
        parts.extend(book.stems().filter_map(|s| book.file(s).cloned()));
        stems.extend(run.world.sound_stems().clone());
    }
    parts.extend(part.book.stems().filter_map(|s| part.book.file(s).cloned()));
    stems.extend(part.stems.clone());
    let book = std::sync::Arc::new(guac_sound::SoundBook::new(parts));

    let usr = dump().join("PS3_GAME/USRDIR");
    let exports = guac_extract::sounds::exports(&usr).expect("global's exports");
    let (mut playable, mut misses) = (0, Vec::new());
    for (archive, unit) in cards {
        let bld = std::fs::read(usr.join(archive)).unwrap();
        let arc = std::fs::read(usr.join(archive).with_extension("arc")).ok();
        let read = guac_extract::sounds::read(archive, &bld, arc.as_deref(), &exports, identity())
            .unwrap_or_else(|e| panic!("{archive}'s sounds: {e}"));
        let stem = stems.get(unit).cloned().unwrap_or_default();
        for s in &read.ir.sounds {
            let name = s.name.clone().unwrap_or_else(|| format!("#{}", s.object));
            match book.lookup(&stem, s.object) {
                guac_sound::Lookup::Playable(_) => playable += 1,
                guac_sound::Lookup::Silent { why, .. } => {
                    misses.push((format!("{archive}: {name}"), format!("{why:?}")))
                }
                guac_sound::Lookup::Unknown => misses.push((
                    format!("{archive}: {name}"),
                    format!("not in the book under {stem:?}"),
                )),
            }
        }
    }
    ((book, stems), playable, misses)
}

/// openspec AS.531: what a played game's clones draw with is in the art
/// part. The part made off the dump into a throwaway extract, Dreadbeard's
/// game on hub stage 2 played to the naive player's loss; every template of
/// a card archive the scripts cloned while it was on names a model, and
/// that model is one the TV's draw takes off the joined archives' part (a
/// static one as a level's spawns draw, a skinned one as its creatures),
/// so the TV, which reads an archive's models as it joins, draws them all.
#[test]
#[ignore = "reads the Giants dump"]
fn a_played_games_card_clones_each_draw_off_the_art_part() {
    use guac_extract::known::KNOWN_DUMPS;
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let base =
        std::path::PathBuf::from(env_or_dotenv("GUAC_EXTRACT_DIR").expect("set GUAC_EXTRACT_DIR"));
    std::fs::create_dir_all(&base).unwrap();
    let tmp = tempfile::Builder::new()
        .prefix("as531-card-models-")
        .tempdir_in(&base)
        .unwrap();
    let root = guac_extract::ExtractRoot::checked(tmp.path().join("extract")).unwrap();
    let mut opened =
        guac_extract::open(&dump(), &root, KNOWN_DUMPS, &|_| {}).expect("the known dump");
    let usr = dump().join("PS3_GAME/USRDIR");
    let ir = guac_extract::intros::IrFormat::Postcard;
    let mut st = guac_extract::stages::ScriptStage::default();
    guac_extract::stages::card_art_part(&mut opened.dir, &usr, ir, &mut st).unwrap();
    assert!(st.failed.is_empty(), "{:?}", st.failed);
    let dir = opened.dir.path().to_path_buf();
    let identity = opened.dir.manifest().identity.clone();

    let played = dreadbeards_games(
        &[(Plan::Play(cards::Policy::Naive), DREADBEARDS_SEEDS[1])],
        20_000,
    );
    assert_eq!(played.games.len(), 1, "{:?}", played.games);
    assert!(played.games[0].ended > 0, "{:?}", played.games);
    assert!(played.stops.is_empty(), "{:#?}", played.stops);
    // What the TV draws off each joined archive's part.
    let mut drawn = std::collections::BTreeSet::new();
    for archive in &played.joined {
        let rel = guac_extract::screens::card_model_path(ir, archive);
        // An archive that places no model (the hand select, the reward
        // sprites) has no file: nothing of it draws.
        let Ok(bytes) = std::fs::read(dir.join(&rel)) else {
            continue;
        };
        let spawns: guac_ir::spawn::SpawnModels = guac_ir::from_postcard(&bytes).unwrap();
        assert_eq!(spawns.identity, identity, "{rel}");
        drawn.extend(
            guacamole::props::spawn_models(&spawns)
                .unwrap()
                .into_iter()
                .map(|m| m.path),
        );
        drawn.extend(
            guacamole::creature_models::spawn_models(&spawns, &identity)
                .into_iter()
                .map(|(p, _)| p),
        );
    }
    let with_models: Vec<(&String, &String)> = played
        .card_clones
        .iter()
        .filter_map(|(n, m)| Some((n, m.as_ref()?)))
        .collect();
    let undrawn: Vec<_> = with_models
        .iter()
        .filter(|(_, m)| !drawn.contains(*m))
        .collect();
    println!(
        "{} archives joined, {} models drawn off them; {} card templates cloned, {} with a model: {:?}; with none: {:?}",
        played.joined.len(),
        drawn.len(),
        played.card_clones.len(),
        with_models.len(),
        with_models
            .iter()
            .map(|(n, m)| format!("{n}={}", m.rsplit('/').next().unwrap_or(m)))
            .collect::<Vec<_>>(),
        played
            .card_clones
            .iter()
            .filter(|(_, m)| m.is_none())
            .map(|(n, _)| n)
            .collect::<Vec<_>>()
    );
    assert!(
        undrawn.is_empty(),
        "cloned with no model to draw: {undrawn:?}"
    );
    // The board, a stone with its pips and face, and a presented creature.
    for piece in ["cardGrid3x3", "skyStone", "cardStrengthx1", "cardPic_"] {
        assert!(
            with_models.iter().any(|(_, m)| m.contains(piece)),
            "no {piece} cloned"
        );
    }
    assert!(
        played
            .joined
            .iter()
            .any(|a| a.starts_with("misc/cardgame_card_")),
        "no stone's asset joined: {:?}",
        played.joined
    );
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// openspec AS.365: the card game's sounds on the TV's sound book. An
/// extract holding the art part (made off the dump into a throwaway dir),
/// the book the TV's level load reads off it over the card streams' and
/// stones' units: every sound the card archives hold looks up by its stem
/// and plays (the misses named), and Dreadbeard's game on hub stage 2,
/// played on that book, starts card game sounds with none the book lacks (a
/// start its own instance limit holds off was found: the original's rule).
#[test]
#[ignore = "reads the Giants dump"]
fn the_card_games_sounds_look_up_on_the_tvs_book_by_their_stems() {
    use guac_extract::known::KNOWN_DUMPS;
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let base =
        std::path::PathBuf::from(env_or_dotenv("GUAC_EXTRACT_DIR").expect("set GUAC_EXTRACT_DIR"));
    std::fs::create_dir_all(&base).unwrap();
    let tmp = tempfile::Builder::new()
        .prefix("as365-card-sounds-")
        .tempdir_in(&base)
        .unwrap();
    let root = guac_extract::ExtractRoot::checked(tmp.path().join("extract")).unwrap();
    let mut opened =
        guac_extract::open(&dump(), &root, KNOWN_DUMPS, &|_| {}).expect("the known dump");
    let usr = dump().join("PS3_GAME/USRDIR");
    let mut st = guac_extract::stages::ScriptStage::default();
    guac_extract::stages::card_art_part(
        &mut opened.dir,
        &usr,
        guac_extract::intros::IrFormat::Postcard,
        &mut st,
    )
    .unwrap();
    assert!(st.failed.is_empty(), "{:?}", st.failed);
    let dir = opened.dir.path().to_path_buf();

    let (stage, _) = STAGES[1];
    let (run, _) = run_on_level(Mode::Play, stage, setup(&[]));
    // The card game's own archives (every hat links too since AS.2105).
    let linked = run
        .world
        .card_streams
        .units
        .iter()
        .filter(|(a, _)| !guacamole::hats::is_hat(a))
        .count();
    let (_, playable, misses) = card_book(&run, &dir);
    println!(
        "{linked} card archives linked; {playable} of their sounds play off the TV's book, misses {misses:?}"
    );
    assert_eq!(linked, 3 + 2 * guac_extract::screens::CARD_STONE_COUNT);
    assert!(misses.is_empty(), "{misses:#?}");
    assert_eq!(playable, 36 + 10 + guac_extract::screens::CARD_STONE_COUNT);
    drop(run);

    let played = dreadbeards_games_with(
        &[(Plan::Play(cards::Policy::Strong), DREADBEARDS_SEEDS[2])],
        20_000,
        Some(&dir),
    );
    println!(
        "a game: {:?}; card sounds started {:?}; not in the book {:?}; held by their own limits {:?}",
        played.games, played.card_plays, played.card_misses, played.card_limited
    );
    assert_eq!(played.games.len(), 1, "{:?}", played.games);
    assert!(played.games[0].ended > 0, "{:?}", played.games);
    assert!(!played.card_plays.is_empty());
    assert!(played.card_misses.is_empty(), "{:?}", played.card_misses);
    assert!(played.stops.is_empty(), "{:#?}", played.stops);
    println!(
        "{:.1} s, load at end: {}",
        started.elapsed().as_secs_f64(),
        load()
    );
}

/// openspec AS.913: the run's model holds the board's strings by default,
/// as the TV's does, and they reach the hub's course: a UI animation just
/// before the board is timed by its text, so the board of the seed-1 quit
/// game starts 10 steps later with them than without (the as-cards-long
/// lane's draw log: 1,398 against 1,388). Fails if the harness's default
/// ever loses them.
#[test]
#[ignore = "reads the Giants dump"]
fn the_boards_strings_are_the_runs_by_default_and_time_its_start() {
    println!("load at start: {}", load());
    let with = dreadbeards_games(&[(Plan::Quit, 1)], 20_000);
    common::CARD_STRINGS.set(false);
    let without = dreadbeards_games(&[(Plan::Quit, 1)], 20_000);
    common::CARD_STRINGS.set(true);
    let (a, b) = (with.games[0].started, without.games[0].started);
    println!("the board started at {a} by default, {b} without the strings");
    assert_eq!(a, b + 10, "by default {a}, without the strings {b}");
    println!("load at end: {}", load());
}

/// openspec AS.2053 (point 6 of chotchki's 2026-12-04 playtest, capture
/// `2026-12-05T03-41-40.231Z-pad`: the figure on a played stone near black
/// against the lit tiles): the board's own atmospherics add zone 300 as the
/// board comes and switch to it, and the zone reads off the run with the
/// lights the board's script gives it (ambient and three diffuse lights of
/// 0x3F3F3F, light 1 from 180 at -45, light 2 from 0 level, light 3 from 180
/// straight down, no fog), so the TV lights the board's figures by it where
/// it refused a zone outside the level's part; after a game quit the hub's
/// zone again. AS.2057: read through what the TV hands its lighting
/// (`atmospherics::asked`, then `lit` over the stage's part), so the
/// hand-over undone fails here.
#[test]
#[ignore = "reads the Giants dump"]
fn the_boards_own_zone_reads_off_the_run_with_its_lights() {
    println!("load at start: {}", load());
    // Quit at the first pick: the board laid and taken down (a lost game
    // leaves it up for the replay).
    let played = dreadbeards_games(&[(Plan::Quit, 1)], 20_000);
    println!("zones: {:?}", played.zones);
    let at = played
        .zones
        .iter()
        .position(|(id, _)| *id == 300)
        .expect("the board's zone");
    let zone = played.zones[at]
        .1
        .expect("lit by the zone read off the run, not refused");
    assert_eq!(zone.id, 300);
    let grey = [0x3F, 0x3F, 0x3F, 0xFF];
    assert_eq!(zone.ambient, grey);
    let lights: Vec<_> = zone
        .lights
        .iter()
        .map(|l| (l.diffuse, l.facing, l.tilt))
        .collect();
    assert_eq!(
        lights,
        [(grey, 180, -45), (grey, 0, 0), (grey, 180, 90)],
        "{zone:?}"
    );
    assert_eq!(zone.fog.on, 0);
    let before = played.zones[..at].last().map(|(id, _)| *id);
    assert!(before.is_some(), "a zone before the board's");
    assert_eq!(
        played.zones.last().map(|(id, _)| *id),
        before,
        "the hub's zone again after the game: {:?}",
        played.zones
    );
    println!("load at end: {}", load());
}

/// `level`'s atmosphere part, read off the disc as the extract reads it.
fn atmosphere_part(level: &str) -> guac_ir::level::Atmosphere {
    let file = std::fs::read(guac_extract::levels::archive_path(
        &dump().join("PS3_GAME/USRDIR"),
        level,
    ))
    .unwrap();
    let archive = guac_formats::iga::Archive::parse(&file).unwrap();
    let bytes = archive
        .read(archive.find("level.bld").unwrap())
        .unwrap()
        .into_owned();
    let igz = guac_formats::igz::Igz::parse(&bytes).unwrap();
    guac_extract::levels::atmosphere(&igz, level, identity())
        .unwrap()
        .ir
}

/// The live clones of a template of the card game's misc streams (openspec
/// AS.880: a stone's asset, the hand select), the misc slot's.
fn misc_clones_live(run: &Run) -> usize {
    let misc: Vec<u16> = run
        .world
        .card_streams
        .units
        .iter()
        .filter(|(a, _)| a.starts_with("misc/"))
        .map(|(_, u)| *u)
        .collect();
    run.world
        .clones()
        .into_iter()
        .filter(|&h| !run.world.removed(h))
        .filter(|&h| {
            run.world
                .actor(h)
                .and_then(|a| a.template)
                .is_some_and(|t| misc.contains(&t.unit))
        })
        .count()
}

/// The quit games of [`a_long_sitting_ends_every_game`] by default; its count
/// by `AS920_GAMES`.
const SITTING_GAMES: u32 = 30;

/// openspec AS.920: a kid's long sitting at Dreadbeard, every game asked
/// again after the last: [`SITTING_GAMES`] games in one run on hub stage 2,
/// each quit at the first pick (its board set up and taken down, as a
/// played game's is), the board's strings in as the TV's model holds them
/// (the harness's default, AS.913).
/// Each ends, and the VM's sliders running as each ends stay far under the
/// pool's 400 ([`guac_script::SLIDERS`]): the card game's looping glow
/// pulses on its sprites outlived the board, about 19 sliders a game held
/// for good, and with the pool full a slide the board waits on landed at
/// once and skipped its block, so the 21st game here (the twelfth played one
/// on the TV) stood at the opponent's first stone for good.
#[test]
#[ignore = "reads the Giants dump"]
fn a_long_sitting_ends_every_game() {
    let started = std::time::Instant::now();
    println!("load at start: {}", load());
    let n: u32 = std::env::var("AS920_GAMES").map_or(SITTING_GAMES, |v| v.parse().unwrap());
    let plans: Vec<(Plan, u32)> = (0..n).map(|i| (Plan::Quit, 1000 + i)).collect();
    let p = dreadbeards_games(&plans, GAME_STEPS.saturating_mul(n));
    let ended = p.games.iter().filter(|g| g.ended > 0).count() as u32;
    println!(
        "{ended} of {n} games ended; sliders as each ended {:?}; {} steps, {:.0} s",
        p.sliders,
        p.steps,
        started.elapsed().as_secs_f64()
    );
    assert_eq!(ended, n, "{:?}", p.games.last());
    let most = p.sliders.iter().copied().max().unwrap_or(0);
    assert!(
        most < guac_script::SLIDERS / 4,
        "sliders held: {:?}",
        p.sliders
    );
    // Nothing of a misc stream's outlives it (openspec AS.880): each quit's
    // hand select's clones go with it.
    println!("misc streams' clones as each ended {:?}", p.misc_clones);
    assert!(p.misc_clones.iter().all(|&n| n == 0), "{:?}", p.misc_clones);
    assert!(p.stops.is_empty(), "{:#?}", p.stops);
    println!("load at end: {}", load());
}

/// openspec AS.1874: past 203 (eleven story adventures done, 203 just)
/// Flynn's talk sends a kid to level 200, which the TV doesn't play
/// (`guacamole::played_levels`): on hub stage 1 at once, on stage 2 (where a
/// save past 203 resumes) after his question, answered yes. The ask is
/// refused, no level change and no level end, and the kid walks on the hub
/// afterwards, a full stick on each of four headings. Talked to again,
/// Flynn sends him again and it's refused again. Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn flynns_send_past_203_to_an_unbuilt_level_is_refused_and_he_walks_on() {
    println!("load at start: {}", load());
    for stage in [HUB_1, "level_hub_2_stage_2"] {
        flynn_past_203(stage);
    }
    println!("load at end: {}", load());
}

fn flynn_past_203(stage: &str) {
    let (mut run, _found) = run_on_level(Mode::Play, stage, setup(&[]));
    let intro = run.placement(
        STAGES
            .iter()
            .find(|(s, _)| *s == stage)
            .map(|(_, i)| *i)
            .expect("the stage's intro"),
    );
    let definition = guacamole::story_save::definition(&run.vm, &run.world).expect("a definition");
    run.vm.native_first(definition);
    let mut stops: Vec<_> = run
        .step_play_with(&mut |vm, id, _| {
            if id == definition {
                mark(vm, 11, true);
            }
            Ok(())
        })
        .unwrap();
    stops.extend(run.step_play().unwrap());
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let joined = run.steps;
    while !run.vm.removed(intro) || cutscene_name(&run).is_some() {
        assert!(
            run.steps < joined + 18000,
            "{stage}: the arrival never let him go"
        );
        stops.extend(run.step_play().unwrap());
    }
    let v = guac_motion::seam::Vec3::from_array;
    let mut sent = Vec::new();
    for k in 1..=2u32 {
        let flynn = talk(&mut run, &mut stops, v(BY_FLYNN), |_| true);
        // His talk's scene played out, the run as it was: no level asked.
        let after = run.steps;
        while cutscene_name(&run).is_some() || guacamole::anchors::scene_holds(&run.vm) {
            assert!(run.steps < after + 3000, "{stage}: held after the refusal");
            stops.extend(run.step_play().unwrap());
        }
        println!(
            "{stage} talk {k}: {flynn:?}; refused {:?}; Change Level {:?}; change {:?}; end {:?}; at {}",
            run.world.refused_level(),
            global(&run, "Change Level"),
            run.world.level_change(),
            run.world.level_end(),
            run.steps
        );
        sent.push(flynn.cutscene.and_then(|c| c.1));
        assert_eq!(
            run.world.refused_level(),
            Some(("level_200", k)),
            "{stage} talk {k}"
        );
        assert_eq!(run.world.level_change(), None, "{stage} talk {k}");
        assert!(run.world.level_end().is_none(), "{stage} talk {k}");
        // He walks: a full stick on each of four headings.
        let mut moved = Vec::new();
        for heading in [0.0f32, 90.0, 180.0, 270.0] {
            run.put(v(BY_CALI), 0.0);
            run.bench.view = heading;
            run.bench.hold_view = true;
            let from = run.hero().pivot;
            run.bench.pads[0] = guacamole::script_engine::Pad {
                stick: guac_motion::stick::Stick::new(0.0, 1.0),
                actions: [false; 4],
                connected: true,
            };
            for _ in 0..120 {
                stops.extend(run.step_play().unwrap());
            }
            run.bench.pads[0].stick = guac_motion::stick::Stick::new(0.0, 0.0);
            moved.push(from.distance(run.hero().pivot));
        }
        println!("{stage} talk {k}: moved {moved:?}");
        assert!(
            moved.iter().filter(|m| **m > 3.0).count() >= 3,
            "{stage}: he walks after talk {k}: {moved:?}"
        );
    }
    println!("{stage}: Flynn's scenes: {sent:?}");
    assert!(
        stops.is_empty(),
        "{stage}: {:#?}",
        stops.iter().map(ToString::to_string).collect::<Vec<_>>()
    );
}

/// openspec AS.1877: what read as a fall off the hub's deck (a hero 365 m
/// from where a walk west from Cali began, `flynns_send_past_203_...`'s
/// fourth heading) is her room's door. Walking south from her spot he goes
/// through her door (`Transition_controller_Calis` fades out and in) and its
/// warp lands him in her room, far above the deck, on its floor, the
/// controller waiting for his way out; the test's next put raced the warp.
/// Nothing stops.
#[test]
#[ignore = "reads the Giants dump"]
fn a_walk_south_from_calis_spot_takes_her_door_not_a_fall() {
    println!("load at start: {}", load());
    let (mut run, _found) = run_on_level(Mode::Play, HUB_1, setup(&[]));
    let intro = run.placement(
        STAGES
            .iter()
            .find(|(s, _)| *s == HUB_1)
            .map(|(_, i)| *i)
            .expect("the stage's intro"),
    );
    let definition = guacamole::story_save::definition(&run.vm, &run.world).expect("a definition");
    run.vm.native_first(definition);
    let mut stops: Vec<_> = run
        .step_play_with(&mut |vm, id, _| {
            if id == definition {
                mark(vm, 11, true);
            }
            Ok(())
        })
        .unwrap();
    stops.extend(run.step_play().unwrap());
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let joined = run.steps;
    while !run.vm.removed(intro) || cutscene_name(&run).is_some() {
        assert!(run.steps < joined + 18000, "the arrival never let him go");
        stops.extend(run.step_play().unwrap());
    }
    let calis = |run: &Run| {
        guacamole::interiors::states(&run.vm, &run.world)
            .into_iter()
            .find(|(n, _)| n == "Transition_controller_Calis")
            .and_then(|(_, b)| b)
    };
    run.put(guac_motion::seam::Vec3::from_array(BY_CALI), 0.0);
    run.bench.view = 180.0;
    run.bench.hold_view = true;
    run.bench.pads[0] = guacamole::script_engine::Pad {
        stick: guac_motion::stick::Stick::new(0.0, 1.0),
        actions: [false; 4],
        connected: true,
    };
    let (mut faded, mut lowest) = (None, f32::MAX);
    for _ in 0..600 {
        stops.extend(run.step_play().unwrap());
        lowest = lowest.min(run.hero().pivot.y);
        if faded.is_none() && calis(&run).is_some_and(|b| b.starts_with("2.")) {
            faded = Some(run.steps);
            run.bench.pads[0].stick = guac_motion::stick::Stick::new(0.0, 0.0);
        }
        if !run.world.landed.is_empty() {
            break;
        }
    }
    for _ in 0..120 {
        if calis(&run).is_some_and(|b| b.starts_with("3.")) {
            break;
        }
        stops.extend(run.step_play().unwrap());
    }
    let at = run.hero().pivot;
    let below = guac_motion::ground::ray(
        &run.bench.world,
        at + guac_motion::seam::Vec3::Y,
        guac_motion::seam::Vec3::NEG_Y,
        3.0,
        &[HERO_BODY],
    );
    println!(
        "her door from step {faded:?}; landed {:?}; him at {at}, ground {:?}, lowest before {lowest:.2}; controller {:?}",
        run.world
            .landed
            .iter()
            .map(|l| (l.at, l.facing))
            .collect::<Vec<_>>(),
        below.map(|b| b.point.y),
        calis(&run)
    );
    assert!(faded.is_some(), "her door never faded");
    assert_eq!(run.world.landed.len(), 1, "her room's warp");
    assert!(lowest > -16.0, "fell off the deck on the way: {lowest}");
    assert!(at.y > 300.0, "in her room, above the deck: {at}");
    assert!(
        below.is_some_and(|b| (at.y - b.point.y).abs() < 0.1),
        "on her room's floor: {at}, {below:?}"
    );
    assert_eq!(calis(&run).as_deref(), Some("3. wait for exit"));
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}

/// The card game's board music (`CardGame_Setup.ai`'s).
const CARD_MUSIC: &str = "snd_ph_card_game_music";

/// The music playing now (openspec AS.2243): the `mu_` beds and the board
/// music, by name.
fn music_playing(run: &Run) -> Vec<String> {
    let mut now: Vec<String> = run
        .world
        .plays()
        .iter()
        .filter_map(|p| p.name.clone())
        .filter(|n| n.starts_with("mu_") || n == CARD_MUSIC)
        .collect();
    now.sort();
    now.dedup();
    now
}

/// What [`Played::music`] holds at step `at`: the last change at or before
/// it.
fn music_at(played: &Played, at: u32) -> Vec<String> {
    played
        .music
        .iter()
        .take_while(|(s, _)| *s <= at)
        .last()
        .map(|m| m.1.clone())
        .unwrap_or_default()
}

/// openspec AS.2243: the hub's card table serves its game through the same
/// `CardGame_Setup.ai`, so its music by the plays list, round a quit, a lost
/// and a won game of the hub's card pirate's: before the first, the hub's own bed;
/// each game's board music from its board (60 steps on); after each game's
/// end (120 steps on)
/// the bed from before the board back and the board music gone, but after a
/// loss, whose replay is a game of its own and keeps the board music.
#[test]
#[ignore = "reads the Giants dump"]
fn the_hub_pirates_table_music_round_a_quit_a_loss_and_a_win() {
    println!("load at start: {}", load());
    let played = dreadbeards_games(
        &[
            (Plan::Quit, DREADBEARDS_SEEDS[0]),
            (Plan::Play(cards::Policy::Naive), DREADBEARDS_SEEDS[1]),
            (Plan::Play(cards::Policy::Strong), DREADBEARDS_SEEDS[2]),
        ],
        40_000,
    );
    for m in &played.music {
        println!("music {m:?}");
    }
    for g in &played.games {
        println!("game {g:?}");
    }
    assert_eq!(played.games.len(), 3, "{:?}", played.games);
    assert!(played.stops.is_empty(), "{:#?}", played.stops);
    let before = music_at(&played, played.games[0].started.saturating_sub(1));
    let bed: Vec<&String> = before.iter().filter(|n| *n != CARD_MUSIC).collect();
    assert_eq!(bed.len(), 1, "one bed before the board: {before:?}");
    let bed = bed[0].clone();
    for g in &played.games {
        let through = music_at(&played, g.started + 60);
        assert!(
            through.iter().any(|n| n == CARD_MUSIC),
            "{g:?}: {through:?}"
        );
        let after = music_at(&played, g.ended + 120);
        if g.board.as_deref() == Some(cards::LOST) {
            assert!(after.iter().any(|n| n == CARD_MUSIC), "{g:?}: {after:?}");
        } else {
            assert_eq!(after, std::slice::from_ref(&bed), "{g:?}");
        }
    }
    println!("load at end: {}", load());
}
