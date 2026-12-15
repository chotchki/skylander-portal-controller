//! The Giants' pushable statues past level 208's (openspec AS.3039, AS.1442):
//! level 203's and level 214's, headless with guacamole's host on the TV's
//! listing. A Giant (Ninjini) set in front of each pushes it over and walks
//! to the chest it stood before; a small figure (Eruptor) gets no prompt,
//! stops at the standing statue and walks away from it. 208's own is
//! `giants_level_208`'s yard chest. Ignored by default; they read
//! `GUAC_GIANTS_DUMP` (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_statues -- --ignored --nocapture`

use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;
use guac_script::Mode;
use guacamole::script_engine::Pad;
use guacamole::story_save::Session;

mod common;

use common::*;

const NINJINI: Character = Character {
    archive: "character/109_djini.bld",
    load_file: "109_Djini",
    toy: 109,
};
const AT_THE_APEX: &str = "chest bouncing at apex waiting for player to open me or go out of range";
const PAYING: &str = "shoot treasure at player";

/// A statue, the chest behind it, and what wakes it first: 203's crusher
/// control takes the middle area's sets off at the level's start and
/// `Trigger_03_middle` brings them back, the statue among them.
struct Statue {
    level: &'static str,
    name: &'static str,
    chest: &'static str,
    woken_by: Option<&'static str>,
}

const LEVEL_203: Statue = Statue {
    level: "level_203_the_machine",
    name: "A_Titan_Pushable_Statue_Template(1)",
    chest: "Chest_giant_push",
    woken_by: Some("Trigger_03_middle"),
};
const LEVEL_214: Statue = Statue {
    level: "level_214_tutotial_2",
    name: "Titan_Pushable_Statue",
    chest: "Chest(3)",
    woken_by: None,
};

/// What [`push`] saw, each script's behaviours as they changed.
#[derive(Debug, Default)]
struct Pushed {
    statue: Vec<(u32, String)>,
    /// His nearest flat distance to the chest, in metres, on the walk at it.
    nearest: f32,
    chest: Vec<(u32, String)>,
    /// Whether he walked 10 m back out along the statue's front.
    left: bool,
    stops: Vec<String>,
}

fn behaviour(run: &Run, name: &str) -> String {
    let h = run.placed(name).0;
    match run.vm.placement_of(h) {
        None => "-".to_owned(),
        Some(id) if run.vm.removed(id) => "removed".to_owned(),
        Some(id) if run.vm.asleep(id) => "asleep".to_owned(),
        Some(id) => run.vm.behaviour(id).unwrap_or("?").to_ascii_lowercase(),
    }
}

fn logged(run: &Run, name: &str, log: &mut Vec<(u32, String)>) -> String {
    let b = behaviour(run, name);
    if log.last().map(|(_, l)| l) != Some(&b) {
        log.push((run.steps, b.clone()));
    }
    b
}

/// One step with `actions`, then the save system's requests answered as
/// the TV's system answers them (the chests wait for the story's start,
/// openspec AU.39), each write handed back done at once.
fn step(
    run: &mut Run,
    session: &mut Session,
    level: &str,
    stops: &mut Vec<String>,
    stick: Stick,
    actions: [bool; 4],
) {
    run.bench.pads[0] = Pad {
        stick,
        actions,
        connected: true,
    };
    stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    let mut spawn = guacamole::scripts::headless_spawner(1 << 50);
    let mut engine = guacamole::script_engine::NoEngine;
    let mut host = guacamole::scripts::WorldHost {
        world: &mut run.world,
        engine: &mut engine,
        generator: &mut run.generator,
        spawn: &mut spawn,
    };
    guacamole::story_save::serve(&mut run.vm, &mut host, session, level)
        .unwrap_or_else(|h| panic!("{h}"));
    if session.take_write().is_some() {
        session.written(&mut run.world.save, Ok(()));
    }
}

fn flat(a: Vec3, b: Vec3) -> f32 {
    Vec3::new(a.x - b.x, 0.0, a.z - b.z).length()
}

fn heading(deg: f32) -> Vec3 {
    Vec3::new(deg.to_radians().sin(), 0.0, deg.to_radians().cos())
}

/// `character` (Eruptor if none) on `s.level` past its intro, the statue
/// woken by its own trigger where one wakes it (stood on), then set 6.7 m
/// out along the statue's facing, facing it: △ tapped once a second for
/// its prompt and mashed through its push; the full stick at the chest,
/// △ mashed at its apex; for a figure that never pushed it, the stick 10 m
/// back out.
fn push(s: &Statue, character: Option<Character>) -> Pushed {
    let mut seen = Pushed {
        nearest: f32::MAX,
        ..Pushed::default()
    };
    let mut session = Session::new(Some("01HOSTPROFILE".into()));
    let mut stops = Vec::new();
    let (mut run, _) = run_on_level(
        Mode::Play,
        s.level,
        Setup {
            character,
            interface: true,
            props: true,
            sounds: true,
            posed_rigs: true,
            static_nodes: true,
            ..Setup::default()
        },
    );
    for _ in 0..2 {
        step(
            &mut run,
            &mut session,
            s.level,
            &mut stops,
            Stick::new(0.0, 0.0),
            [false; 4],
        );
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    // Its intro skipped as a player skips it.
    for k in 0..9000u32 {
        if k > 300 && cutscene_name(&run).is_none() && !guacamole::anchors::scene_holds(&run.vm) {
            break;
        }
        let skip = k % 20 == 10;
        step(
            &mut run,
            &mut session,
            s.level,
            &mut stops,
            Stick::new(0.0, 0.0),
            [false, false, false, skip],
        );
    }
    if let Some(trigger) = s.woken_by {
        let at = run.at(trigger);
        run.put(at + Vec3::new(0.0, 1.0, 0.0), 0.0);
        for _ in 0..120 {
            step(
                &mut run,
                &mut session,
                s.level,
                &mut stops,
                Stick::new(0.0, 0.0),
                [false; 4],
            );
        }
    }
    let (h, at) = run.placed(s.name);
    let yaw = run.world.actor(h).unwrap().angles.facing;
    let front = at + heading(yaw) * 6.7;
    run.put(front + Vec3::new(0.0, 1.0, 0.0), yaw + 180.0);
    for _ in 0..60 {
        step(
            &mut run,
            &mut session,
            s.level,
            &mut stops,
            Stick::new(0.0, 0.0),
            [false; 4],
        );
        logged(&run, s.name, &mut seen.statue);
    }
    for k in 0..3000u32 {
        let b = logged(&run, s.name, &mut seen.statue);
        if b == "relase" || (b == "wait for prompt" && k > 900) {
            break;
        }
        let press = if b == "wait for prompt" {
            k % 30 == 0
        } else {
            k % 8 < 4
        };
        step(
            &mut run,
            &mut session,
            s.level,
            &mut stops,
            Stick::new(0.0, 0.0),
            [false, false, false, press],
        );
    }
    for _ in 0..60 {
        step(
            &mut run,
            &mut session,
            s.level,
            &mut stops,
            Stick::new(0.0, 0.0),
            [false; 4],
        );
        logged(&run, s.name, &mut seen.statue);
    }
    // The full stick at the chest until 4.5 m off or 4 s without nearing.
    let chest = run.at(s.chest);
    let mut since = 0;
    for _ in 0..1500 {
        let me = run.hero().pivot;
        let d = flat(me, chest);
        if d < seen.nearest - 0.05 {
            (seen.nearest, since) = (d, 0);
        } else {
            since += 1;
        }
        if d < 4.5 || since > 240 {
            break;
        }
        run.bench.view = (chest.x - me.x).atan2(chest.z - me.z).to_degrees();
        run.bench.hold_view = true;
        step(
            &mut run,
            &mut session,
            s.level,
            &mut stops,
            Stick::new(0.0, 1.0),
            [false; 4],
        );
        logged(&run, s.chest, &mut seen.chest);
    }
    run.bench.hold_view = false;
    seen.nearest = seen.nearest.min(flat(run.hero().pivot, chest));
    for k in 0..900u32 {
        let b = logged(&run, s.chest, &mut seen.chest);
        if b == PAYING {
            break;
        }
        let mash = b == AT_THE_APEX && k % 8 < 2;
        step(
            &mut run,
            &mut session,
            s.level,
            &mut stops,
            Stick::new(0.0, 0.0),
            [false, false, false, mash],
        );
    }
    if !seen.statue.iter().any(|(_, b)| b == "relase") {
        let out = front + heading(yaw) * 10.0;
        for _ in 0..900 {
            let me = run.hero().pivot;
            if flat(me, out) < 1.0 {
                seen.left = true;
                break;
            }
            run.bench.view = (out.x - me.x).atan2(out.z - me.z).to_degrees();
            run.bench.hold_view = true;
            step(
                &mut run,
                &mut session,
                s.level,
                &mut stops,
                Stick::new(0.0, 1.0),
                [false; 4],
            );
        }
    }
    seen.stops = stops;
    seen
}

fn assert_pushed(seen: &Pushed) {
    assert!(seen.stops.is_empty(), "{:?}", seen.stops);
    let had = |b: &str| seen.statue.iter().any(|(_, l)| l == b);
    assert!(
        had("fall") && had("relase"),
        "pushed over: {:?}",
        seen.statue
    );
    assert!(
        seen.nearest < 6.0,
        "to the chest (it rises before him): {}",
        seen.nearest
    );
    assert!(
        seen.chest.iter().any(|(_, b)| b == PAYING),
        "the chest opened: {:?}",
        seen.chest
    );
}

fn assert_held(seen: &Pushed) {
    assert!(seen.stops.is_empty(), "{:?}", seen.stops);
    assert!(
        seen.statue
            .iter()
            .all(|(_, b)| b == "wait for prompt" || b == "asleep"),
        "no prompt taken: {:?}",
        seen.statue
    );
    assert!(
        seen.nearest > 15.0,
        "held short of the chest: {}",
        seen.nearest
    );
    assert!(
        seen.chest.iter().all(|(_, b)| b != PAYING),
        "{:?}",
        seen.chest
    );
    assert!(seen.left, "he walks away from the statue");
}

/// openspec AS.1442, AS.3039: level 203's statue, once `Trigger_03_middle`
/// brought it back, pushed over by Ninjini, and `Chest_giant_push` behind it
/// opened.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_statue_pushed_by_a_giant() {
    println!("load at start: {}", load());
    let seen = push(&LEVEL_203, Some(NINJINI));
    println!("{seen:?}");
    assert_pushed(&seen);
    println!("load at end: {}", load());
}

/// openspec AS.3039: Eruptor at 203's statue: no prompt, held short of its
/// chest, free to walk off.
#[test]
#[ignore = "reads the Giants dump"]
fn level_203s_statue_holds_a_small_figure() {
    println!("load at start: {}", load());
    let seen = push(&LEVEL_203, None);
    println!("{seen:?}");
    assert_held(&seen);
    println!("load at end: {}", load());
}

/// openspec AS.3039: level 214's statue pushed over by Ninjini (its head's
/// own script listed), and `Chest(3)` behind it opened.
#[test]
#[ignore = "reads the Giants dump"]
fn level_214s_statue_pushed_by_a_giant() {
    println!("load at start: {}", load());
    let seen = push(&LEVEL_214, Some(NINJINI));
    println!("{seen:?}");
    assert_pushed(&seen);
    println!("load at end: {}", load());
}

/// openspec AS.3039: Eruptor at 214's statue: no prompt, held short of its
/// chest, free to walk off.
#[test]
#[ignore = "reads the Giants dump"]
fn level_214s_statue_holds_a_small_figure() {
    println!("load at start: {}", load());
    let seen = push(&LEVEL_214, None);
    println!("{seen:?}");
    assert_held(&seen);
    println!("load at end: {}", load());
}
