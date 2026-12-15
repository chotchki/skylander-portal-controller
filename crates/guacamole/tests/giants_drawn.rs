//! What the TV draws of a level's skinned actors (openspec AS.2710,
//! AS.3040), asked of the TV's own rule (`creature_models::wanted`) over
//! the creature set the TV loads for the level (`skinned_models`):
//! level 213's goats and the hub stages' radios, whose scripts the listing
//! names by path. Ignored by default; they read `GUAC_GIANTS_DUMP` (process
//! env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_drawn -- --ignored --nocapture`

use guac_motion::stick::Stick;
use guac_script::Mode;
use guacamole::script_engine::Pad;

mod common;

use common::*;

/// The run on `level` joined and stood `steps`, the stick let go.
fn stood(level: &str, steps: u32) -> (Run, Vec<String>) {
    let (mut run, _) = run_on_level(
        Mode::Play,
        level,
        Setup {
            interface: true,
            props: true,
            sounds: true,
            posed_rigs: true,
            static_nodes: true,
            ..Setup::default()
        },
    );
    let mut stops = Vec::new();
    for k in 0..steps + 2 {
        if k == 2 {
            run.join().unwrap_or_else(|h| panic!("{h}"));
        }
        run.bench.pads[0] = Pad {
            stick: Stick::new(0.0, 0.0),
            actions: [false; 4],
            connected: true,
        };
        stops.extend(run.step_play().unwrap().iter().map(ToString::to_string));
    }
    (run, stops)
}

/// The placements named `name` the TV's rule draws, with the level's
/// creature set as the TV loads it, each on a model the set holds (a walked
/// creature is wanted whether or not its model loaded; the TV draws it only
/// once it has).
fn drawn(run: &Run, level: &str, name: &str) -> usize {
    let models: Vec<String> = skinned_models_of(level)
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    let inert = run.vm.inert();
    guacamole::creature_models::wanted(
        &run.world,
        |h| run.vm.placement_of(h).is_some() && !inert.contains(&h),
        |p| models.iter().any(|m| m == p),
    )
    .iter()
    .filter(|(h, path)| run.world.name(*h) == name && models.contains(path))
    .count()
}

/// openspec AS.2710: level 213's two goats (`Goat_Jumping_Pit.ai`, listed
/// by path) are drawn from the start: their model is in the set.
#[test]
#[ignore = "reads the Giants dump"]
fn level_213s_goats_are_drawn() {
    println!("load at start: {}", load());
    let level = "level_213_tutotial";
    let (run, stops) = stood(level, 300);
    assert!(stops.is_empty(), "{stops:?}");
    for goat in ["Sheep_1", "Sheep_3"] {
        assert_eq!(drawn(&run, level, goat), 1, "{goat}");
    }
    println!("load at end: {}", load());
}

/// openspec AS.2710: each hub stage's radio (`snd_jukebox_controller.ai`,
/// listed by path) is drawn: its model is in the set.
#[test]
#[ignore = "reads the Giants dump"]
fn the_hub_stages_radios_are_drawn() {
    println!("load at start: {}", load());
    for stage in 1..=4 {
        let level = format!("level_hub_2_stage_{stage}");
        let (run, stops) = stood(&level, 900);
        assert!(stops.is_empty(), "{level}: {stops:?}");
        assert_eq!(drawn(&run, &level, "Radio"), 1, "{level}");
    }
    println!("load at end: {}", load());
}
