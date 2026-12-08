//! chotchki's playtest of 2026-12-04 on level 205, the as-pt04-reads lane's
//! points (openspec AS.2073, AS.2074), headless with guacamole's host on the
//! TV's listing for the level. Ignored by default; they read
//! `GUAC_GIANTS_DUMP` (process env, else `.env.dev`):
//!
//! `cargo test -p guacamole --profile disc --test giants_pt04_reads -- --ignored --nocapture`

use guac_motion::seam::Vec3;
use guac_motion::stick::Stick;
use guac_script::Mode;
use guacamole::script_engine::Pad;

mod common;

use common::*;

const LEVEL_205: &str = "level_205_piratecards";

/// The round room's trunk his capture has her aim on.
const TRUNK: &str = "mabu_trunk(2)";

/// Where she stood in his capture (`2026-12-05T03-33-22.871Z-pad`).
const HER_SPOT: Vec3 = Vec3::new(379.98, -297.0, 390.15);

/// The round room's door: its controller warps the hero in and wakes the
/// room's props (put in without it they sleep and nothing breaks).
const ROOM_DOOR: &str = "Interior_Controller_1";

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

/// A hero's figure: his archive is his load file lowercased under `character/`.
fn hero(load_file: &'static str, toy: u16) -> Character {
    Character {
        archive: Box::leak(format!("character/{}.bld", load_file.to_lowercase()).into_boxed_str()),
        load_file,
        toy,
    }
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

/// Whether `name`'s placement has been taken off (a breakable broken).
fn taken(run: &Run, name: &str) -> bool {
    let p = run
        .files
        .placed
        .iter()
        .find(|p| p.obj.unit == LEVEL && p.name == name)
        .unwrap_or_else(|| panic!("{name} placed"));
    run.world.taken_off(p.obj)
}

/// `who` past 205's intro (skipped) and into the round room by its door,
/// then put `dist` m from [`TRUNK`] on the line to [`HER_SPOT`] (or walked
/// into it until held, for `None`): the step the trunk breaks under attack 1
/// pressed every 40 steps with the view on it, within `cap` steps.
fn throws_at_the_trunk(who: Character, dist: Option<f32>, cap: u32) -> Option<u32> {
    let mut stops = Vec::new();
    let mut run = joined(&mut stops, Some(who));
    for k in 0..400u32 {
        still(
            &mut run,
            &mut stops,
            [false, false, false, k > 120 && k % 20 == 10],
        );
    }
    run.put(run.placed(ROOM_DOOR).1, 0.0);
    let inside = (0..600u32).find(|_| {
        still(&mut run, &mut stops, [false; 4]);
        run.hero().pivot.y < -250.0
    });
    assert!(
        inside.is_some(),
        "into the round room: {}",
        run.hero().pivot
    );
    for _ in 0..120 {
        still(&mut run, &mut stops, [false; 4]);
    }
    let trunk = run.at(TRUNK);
    let toward = |run: &mut Run| {
        let me = run.hero().pivot;
        run.bench.view = (trunk.x - me.x).atan2(trunk.z - me.z).to_degrees();
        run.bench.hold_view = true;
    };
    let along = (HER_SPOT - trunk).normalize();
    run.put(trunk + along * dist.unwrap_or(3.6), 297.35);
    for _ in 0..90 {
        still(&mut run, &mut stops, [false; 4]);
    }
    if dist.is_none() {
        for _ in 0..120 {
            toward(&mut run);
            step(&mut run, &mut stops, Stick::new(0.0, 1.0), [false; 4]);
        }
        for _ in 0..30 {
            still(&mut run, &mut stops, [false; 4]);
        }
    }
    let from = run.hero().pivot;
    let gap = (from - trunk).length();
    assert!(!taken(&run, TRUNK), "standing before the throws");
    let broke = (0..cap).find(|k| {
        toward(&mut run);
        still(&mut run, &mut stops, [k % 40 < 4, false, false, false]);
        taken(&run, TRUNK)
    });
    println!(
        "{} {:?}: from {from} ({gap:.2} m to the trunk's pivot), broken at {broke:?}; stops {stops:?}",
        who.load_file, dist
    );
    assert!(stops.is_empty(), "{stops:#?}");
    broke
}

/// openspec AS.2073 (capture `2026-12-05T03-33-22.871Z-pad`): Chill's
/// javelin, aimed at a trunk, holds 3 ft over the ground under it
/// (`Projectiles.ai`'s trace ground); with the trunk's own top for that
/// ground it flew over every trunk. Her first throw breaks the round room's
/// trunk from 1.8 m (where he stood), 3.6 m and walked into it until held.
#[test]
#[ignore = "reads the Giants dump"]
fn chills_javelin_breaks_a_trunk_from_near_far_and_point_blank() {
    println!("load at start: {}", load());
    for dist in [Some(1.8), Some(3.6), None] {
        let broke = throws_at_the_trunk(hero("106_IceSorc", 106), dist, 240);
        // Her throw spawns its javelin about 5 steps after the press; one
        // throw is 40 steps.
        assert!(
            broke.is_some_and(|k| k < 40),
            "broken by her first throw from {dist:?}: {broke:?}"
        );
    }
    println!("load at end: {}", load());
}

/// openspec AS.2073: a second hero whose shot holds over the ground under
/// its target (`019_GoldBullet`, Trigger Happy's) breaks the same trunk
/// from 1.8 m.
#[test]
#[ignore = "reads the Giants dump"]
fn a_second_ranged_hero_breaks_the_trunk_from_near() {
    println!("load at start: {}", load());
    let broke = throws_at_the_trunk(hero("019_GoldenCheat", 19), Some(1.8), 240);
    assert!(broke.is_some(), "broken from 1.8 m: {broke:?}");
    println!("load at end: {}", load());
}

/// openspec AS.2214: Zook's rocket is born against his own body; its solid
/// doesn't meet actors, and stopped there by the engine's sweep it hung where
/// it was born until his next shot. From 1.8 m his first breaks the trunk.
#[test]
#[ignore = "reads the Giants dump"]
fn zooks_first_rocket_breaks_the_trunk_from_near() {
    println!("load at start: {}", load());
    let broke = throws_at_the_trunk(hero("025_BamBazooker", 25), Some(1.8), 240);
    assert!(
        broke.is_some_and(|k| k < 40),
        "broken by his first rocket from 1.8 m: {broke:?}"
    );
    println!("load at end: {}", load());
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
