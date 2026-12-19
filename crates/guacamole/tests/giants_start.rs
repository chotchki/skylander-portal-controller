//! The start's scripts on chapter 1's props (openspec AG.60), headless over
//! `GUAC_GIANTS_DUMP` in strict mode: what they wake, clone, rescale and
//! reshape at the level's start, the members they reach, and the clones
//! the TV draws (AS.63's rule, [`guacamole::props::clones_draw`]: static as
//! props, skinned as creatures) held to what they make.
//! Their places against AG.7's live reads are `giants_props`'.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::*;
use guac_script::Mode;
use guacamole::props::UNDRAWN_SPAWNS;

/// The start's clones' templates that draw nothing on the TV, each with
/// why (AS.63's rule: the pebbles by name, `UNDRAWN_SPAWNS`, a marker that
/// shows nothing, `props::see_through`): every other template the start
/// clones with a model is drawn, static or skinned.
const UNDRAWN: [(&str, &str); 6] = [
    (
        "Boulder_Titan_Pebble_01(1)",
        "on the boulder's attach nodes",
    ),
    (
        "Boulder_Titan_Pebble_02(1)",
        "on the boulder's attach nodes",
    ),
    (
        "Boulder_Titan_Pebble_03(1)",
        "on the boulder's attach nodes",
    ),
    (
        "Boulder_Titan_Pebble_04(1)",
        "on the boulder's attach nodes",
    ),
    (
        "Boulder_Titan_Pebble_05(1)",
        "on the boulder's attach nodes",
    ),
    ("Canon_Barrel_Marker", "shows nothing"),
];

#[test]
#[ignore = "disc: GUAC_GIANTS_DUMP (AG.60)"]
fn the_starts_scripts_run_strict_and_make_what_the_tv_draws() {
    let started = std::time::Instant::now();
    let (mut run, _) = run_on_with(
        Mode::Strict,
        Setup {
            props: true,
            ..Setup::default()
        },
    );
    for i in 0..600 {
        run.step().unwrap_or_else(|h| panic!("step {i}: {h}"));
    }
    println!(
        "600 steps strict in {:.1} s; {}",
        started.elapsed().as_secs_f64(),
        load()
    );
    // The members the run reached, against AH.34's ceiling as AG.28's
    // camera volumes and activator raised it.
    let reached = run.vm.reached().len();
    println!("members reached: {reached} (AG.28's ceiling 325)");
    assert!(reached <= 325, "{reached}");

    // The clones the start made, by template, and which the TV draws.
    let mut clones: BTreeMap<String, usize> = BTreeMap::new();
    for c in run.world.clones() {
        let a = run.world.actor(c).unwrap();
        let Some(t) = a.template.and_then(|t| run.world.template(t)) else {
            continue;
        };
        if t.obj.unit != LEVEL {
            continue;
        }
        *clones.entry(t.name.clone()).or_default() += 1;
    }
    println!("the level's templates cloned: {clones:?}");
    // The skinned models the TV draws the skinned templates' clones with
    // (AG.150, AS.63), as the census's disc test reads them.
    let skinned: Vec<String> = skinned_models().into_iter().map(|(p, _)| p).collect();
    let drawn: BTreeSet<&str> = clones
        .keys()
        .map(String::as_str)
        .filter(|name| clones_drawn(&run, &skinned, name))
        .collect();
    println!("drawn on the TV: {drawn:?}");
    for name in clones.keys() {
        let undrawn = UNDRAWN.iter().find(|(n, _)| n == name);
        assert!(
            drawn.contains(name.as_str()) != undrawn.is_some(),
            "{name}: drawn {}, listed undrawn {undrawn:?}",
            drawn.contains(name.as_str())
        );
    }
    for name in UNDRAWN_SPAWNS {
        assert!(
            run.files
                .placed
                .iter()
                .any(|p| p.obj.unit == LEVEL && p.name == name),
            "{name} isn't a template of the level"
        );
    }
}

/// The clones level 214's start makes (openspec AS.63), each drawn by the
/// rule off 214's own props part or named left out: its six red push
/// blocks, the spike gate's spikes, holes and enemy gate lock, the Chompy
/// spawners' pods (skinned, scripted by nothing) and the undead Chompies,
/// and since AS.57 and AS.60 the bombs, the ship's parts and the intro's
/// actors (Flynn, Cali and the camera rigs since AS.81 and AS.78); the Titan
/// boulders' pebbles by name, a template with no model drawing nothing.
/// Play mode, Eruptor joined at its start, his intro played to its end
/// (AS.81: its camera shots last their clips, AS.78), then 600 steps.
#[test]
#[ignore = "disc: GUAC_GIANTS_DUMP (AS.63)"]
fn level_214s_start_clones_draw_by_the_rule() {
    const LEVEL_214: &str = "level_214_tutotial_2";
    let started = std::time::Instant::now();
    let (mut run, _) = run_on_level(
        Mode::Play,
        LEVEL_214,
        Setup {
            props: true,
            interface: true,
            ..Setup::default()
        },
    );
    let mut stops = Vec::new();
    for _ in 0..2 {
        stops.extend(run.step_play().unwrap());
    }
    run.join().unwrap_or_else(|h| panic!("{h}"));
    let intro = run.placement("214_Intro_IGC");
    while !run.vm.removed(intro) {
        assert!(run.steps < 6000, "the intro over by step {}", run.steps);
        stops.extend(run.step_play().unwrap());
    }
    for _ in 0..600 {
        stops.extend(run.step_play().unwrap());
    }
    let mut clones: BTreeMap<String, usize> = BTreeMap::new();
    for c in run.world.clones() {
        let a = run.world.actor(c).unwrap();
        let Some(t) = a.template.and_then(|t| run.world.template(t)) else {
            continue;
        };
        if t.obj.unit == LEVEL {
            *clones.entry(t.name.clone()).or_default() += 1;
        }
    }
    let skinned: Vec<String> = skinned_models_of(LEVEL_214)
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    let drawn: BTreeSet<&str> = clones
        .keys()
        .map(String::as_str)
        .filter(|name| clones_drawn(&run, &skinned, name))
        .collect();
    println!(
        "214's start clones {clones:?}; drawn {drawn:?}; {:.1} s, {}",
        started.elapsed().as_secs_f64(),
        load()
    );
    for name in clones.keys() {
        // A template with no model (a hint's marker) has nothing to draw.
        let modelled = run
            .files
            .placed
            .iter()
            .any(|p| p.obj.unit == LEVEL && p.name == *name && p.model.is_some());
        assert_eq!(
            drawn.contains(name.as_str()),
            modelled && !UNDRAWN_SPAWNS.contains(&name.as_str()),
            "{name}"
        );
    }
    for name in [
        "0_Push_Block_Art_Stone_Red",
        "Gate_Spikes_Spike",
        "Gate_Spikes_Hole",
        "Lock_EnemyGate",
        "Enemy_ChompySpawner_Pod",
        "_Template_Undead_Chompy",
        // The intro's (AS.81).
        "Flynn_NPC",
        "Cali_NPC",
    ] {
        assert!(drawn.contains(name), "{name} drawn");
    }
    assert_eq!(clones["0_Push_Block_Art_Stone_Red"], 6);
    // Three: each spawner clones its pod in its STARTUP whatever its state,
    // and the activity rule wakes all three of the first island's as the
    // level starts, the Root Runner its scene introduces (openspec AS.450,
    // `Enemy_Chompy_Spawner(3)`) with the other two, so its pod stands on
    // its ledge from the start; the scene only turns the camera on it.
    assert_eq!(clones["Enemy_ChompySpawner_Pod"], 3);
    assert!(stops.is_empty(), "{stops:?}");
}

/// What the TV's listing lists of each landed level's install (openspec
/// AS.3090) and of 206, built ahead of the story (AS.3200), counted by the file a placement is in: the level's, the hero's
/// own (his walker scripts) and the card streams'; and the level's
/// placements the TV lists and the bench doesn't (AS.3091: their scripts
/// are on the TV's listing through every modelled character's walker
/// scripts or the locks a build that plays them lists, which the bench's
/// default Eruptor doesn't run; none of them has run in a disc test).
const TV_LISTS: [(&str, usize, usize, usize, &[&str]); 13] = [
    ("level_213_tutotial", 373, 8, 96, &[]),
    ("level_214_tutotial_2", 470, 8, 270, &[]),
    (
        "level_201",
        597,
        8,
        270,
        &[
            "Accolades_Macros_Life#1",
            "FX_Combo_UI#1",
            "PortalEntry_Life_Macros#1",
        ],
    ),
    (
        "level_203_the_machine",
        594,
        8,
        270,
        &[
            "FX_Shockwave#1",
            "Homing_Projectiles#1",
            "Lock_Template_control_room#1",
        ],
    ),
    ("level_205_piratecards", 429, 8, 270, &["FX_Shockwave#1"]),
    (
        "level_208_ice",
        428,
        8,
        270,
        &[
            "008_FireDragon_Evil#1",
            "008_FireDragon_Tuning Actor#1",
            "FX_Shockwave#1",
        ],
    ),
    (
        "level_209_giantrobot",
        396,
        8,
        270,
        &[
            "Homing_Projectiles#1",
            "Lock_Casing01#1",
            "Lock_Casing02#1",
            "Lock_Casing03#1",
            "Lock_Casing04#1",
            "Lock_Template_2#1",
            "Lock_Template_4#1",
            "Lock_Template_6#1",
            "Lock_Template_7#1",
        ],
    ),
    // 210's 677: the troll lobbers' grenades by script since AS.3195, one;
    // `level_210::CRUSHER_SCRIPTS` since AS.2949, 50 placements.
    // `level_210::WAY_3`'s clone `Enemy_ChompySpawner_Mobile(4)` (AS.3140)
    // is the bench's alone: the TV holds it off till Setup_004 is built
    // (AS.3580, `level_210::HELD_OFF_TV`).
    (
        "level_210_thevillage",
        677,
        8,
        270,
        &["bench: level/Enemy_ChompySpawner_Mobile(4)#1"],
    ),
    // 206's 295: AS.3195-3196's castle wall fight, furnace and dynamite
    // wall, the scene's stand-in clone and the grenades; AS.3295's third
    // fight (its 14 foes and its controller's 12) and AS.3296's fields
    // scene, hotspot and first lock, the lock on the TV's side alone.
    (
        "level_206",
        295,
        8,
        270,
        &[
            "014_GillGrunt_Evil#1",
            "014_GillGrunt_Tuning#1",
            "Accolades_Macros_Water#1",
            "FX_Shockwave#1",
            "Lock_Template_first#1",
            "Macros_ChargeMeter#1",
            "PortalEntry_Water_Macros#1",
        ],
    ),
    ("level_hub_2_stage_1", 88, 8, 269, &["PuzzleLock#1"]),
    ("level_hub_2_stage_2", 70, 8, 269, &[]),
    ("level_hub_2_stage_3", 63, 8, 269, &[]),
    ("level_hub_2_stage_4", 85, 8, 269, &[]),
];

/// openspec AS.3090: on every landed level and hub stage the TV's listing
/// (`scripts::tv_config`, as a build that plays the locks makes it) lists
/// what [`TV_LISTS`] counts, and the bench's (`run_on_level`, built without
/// `tv_config`) lists the same but for that table's TV-only placements: a
/// piece the TV's listing drops (the walkers, the cards, the locks) moves a
/// count or shows as listed on the bench alone, on every level that has it.
/// The rows each install holds ([`guacamole::placement_states::rows`]) agree.
#[test]
#[ignore = "reads the Giants dump and GUAC_EXTRACT_DIR"]
fn every_levels_tv_listing_is_counted_and_the_benchs() {
    let mut wrong = Vec::new();
    for (level, at_level, hero, cards, tv_alone) in TV_LISTS {
        let setup = Setup {
            interface: true,
            props: true,
            sounds: true,
            posed_rigs: true,
            static_nodes: true,
            ..Setup::default()
        };
        let got = tv_install_against_the_bench(level, setup);
        let class = |c: &str| {
            got.tv_listed
                .iter()
                .filter(|l| match c {
                    "level" | "hero" => l.starts_with(&format!("{c}/")),
                    _ => !l.starts_with("level/") && !l.starts_with("hero/"),
                })
                .count()
        };
        let counted = (class("level"), class("hero"), class("cards"));
        println!(
            "{level}: listed {counted:?}, rows differing {}",
            got.rows_differ.len()
        );
        if counted != (at_level, hero, cards) {
            wrong.push(format!(
                "{level}: counted {counted:?}, want {:?}",
                (at_level, hero, cards)
            ));
        }
        // A row's entry is on the TV alone unless it names its side
        // (`bench: `, what the TV holds off: AS.3580).
        let want: Vec<String> = tv_alone
            .iter()
            .map(|n| match n.starts_with("bench: ") {
                true => (*n).to_owned(),
                false => format!("TV: level/{n}"),
            })
            .collect();
        if got.listed_differ != want {
            wrong.push(format!(
                "{level}: on one side alone {:?}, want {want:?}",
                got.listed_differ
            ));
        }
        if !got.rows_differ.is_empty() {
            wrong.push(format!("{level}: rows differ {:?}", got.rows_differ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
