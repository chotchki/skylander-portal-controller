//! chotchki's playtest of 2026-12-04 on level 205, the as-pt04-reads lane's
//! point (openspec AS.2074; AS.2073's tests went with its ground rule to a patch, AS.2214), headless with guacamole's host on the
//! TV's listing for the level. Ignored by default; they read
//! `GUAC_GIANTS_DUMP` (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_pt04_reads -- --ignored --nocapture`

use guac_motion::stick::Stick;
use guac_script::Mode;
use guacamole::script_engine::Pad;

mod common;

use common::*;

const LEVEL_205: &str = "level_205_piratecards";

fn setup(character: Option<Character>) -> Setup {
    Setup {
        interface: true,
        props: true,
        sounds: true,
        posed_rigs: true,
        character,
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

/// The run joined at 205's start, its intro played (not skipped).
fn joined(stops: &mut Vec<String>, character: Option<Character>) -> Run {
    let (mut run, _) = run_on_level(Mode::Play, LEVEL_205, setup(character));
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    run
}

/// openspec AS.2074 (capture `2026-12-05T03-32-02.997Z-pad`): 205's arrival
/// scene stands `Mechanic_Clone` by the tent for Bowers, who sleeps through
/// it (his own hat goes with his sleep). The double's own script hangs
/// `Pirate_Hat_Showman` on his node 0 at 130 % at its STARTUP: the hat is on
/// him from the first step he's in the scene to the scene's end.
#[test]
#[ignore = "reads the Giants dump"]
fn the_arrival_scenes_mechanic_wears_his_hat_from_his_first_step() {
    println!("load at start: {}", load());
    let mut stops = Vec::new();
    let mut run = joined(&mut stops, None);
    // Every double running the double's script is listed, the outro's
    // too, which this run never reaches (the as-pt04-reads review: the
    // outro's left off passed the walk below).
    let doubles: Vec<String> = run
        .files
        .placed
        .iter()
        .filter(|p| {
            p.script
                .as_deref()
                .is_some_and(|s| s.ends_with("/205_Mechanic_Clone.ai"))
        })
        .map(|p| p.name.clone())
        .collect();
    assert_eq!(doubles.len(), 2, "{doubles:?}");
    for p in run
        .files
        .placed
        .iter()
        .filter(|p| doubles.contains(&p.name))
    {
        let script = p.script.as_deref().unwrap();
        assert!(
            run.vm.config().whitelist.lists(&p.name, script),
            "{} off the listing",
            p.name
        );
    }
    let (mut first, mut steps_in, mut hatted) = (None, 0u32, 0u32);
    for _ in 0..6000u32 {
        still(&mut run, &mut stops, [false; 4]);
        let Some(double) = run.world.clones().into_iter().find(|&h| {
            run.world.name(h) == "Mechanic_Clone" && run.world.actor(h).is_some_and(|a| !a.removed)
        }) else {
            if first.is_some() {
                break;
            }
            continue;
        };
        first.get_or_insert(run.steps);
        steps_in += 1;
        let hat = run.world.clones().into_iter().find(|&h| {
            run.world.name(h) == "Pirate_Hat_Showman"
                && run
                    .world
                    .actor(h)
                    .is_some_and(|a| !a.removed && run.world.node_owner(a.attach) == Some(double))
        });
        let Some(hat) = hat else {
            panic!(
                "no hat on the scene's mechanic at step {} ({steps_in} steps in)",
                run.steps
            );
        };
        hatted += 1;
        if steps_in == 1 {
            let scale = run.world.actor(double).unwrap().scale;
            let hat_scale = run.world.actor(hat).unwrap().scale;
            println!(
                "first step {}: him at {scale:?}, the hat at {hat_scale:?}",
                run.steps
            );
            assert_eq!(scale, [130.0; 3], "his script's 130 %");
            assert_eq!(hat_scale, [130.0; 3], "the hat's 130 %");
        }
    }
    println!(
        "the double from step {first:?}, {steps_in} steps, hatted on {hatted}; stops {stops:?}"
    );
    assert!(first.is_some(), "the scene's mechanic");
    assert!(steps_in > 1000, "through the scene: {steps_in}");
    // The pirate himself, awake as the double goes, wears his own hat at
    // his own script's 155 % (`205_Mechanic.ai`): the scene's end grows
    // him from the double's 130 %, both the disc's numbers.
    let (pirate, _) = run.placed("Bowers");
    let mut awake = None;
    for _ in 0..300u32 {
        let id = run.vm.placement_of(pirate).expect("the tent pirate");
        if !run.vm.asleep(id) && !run.vm.removed(id) {
            awake = Some(run.steps);
            break;
        }
        still(&mut run, &mut stops, [false; 4]);
    }
    let awake = awake.expect("the tent pirate awake after the scene");
    let hat = run.world.clones().into_iter().find(|&h| {
        run.world.name(h) == "Pirate_Hat_Showman"
            && run
                .world
                .actor(h)
                .is_some_and(|a| !a.removed && run.world.node_owner(a.attach) == Some(pirate))
    });
    let scale = run.world.actor(pirate).unwrap().scale;
    println!(
        "the pirate awake at step {awake}, at {scale:?}, hatted {}",
        hat.is_some()
    );
    assert!(hat.is_some(), "his own hat on him");
    assert_eq!(scale, [155.0; 3], "his script's 155 %");
    assert!(stops.is_empty(), "{stops:#?}");
    println!("load at end: {}", load());
}
